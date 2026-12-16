//! Le dossier de fonds d'ecran choisi par l'utilisateur.
//!
//! L'interface ne donne jamais de chemin absolu : c'est ici que le selecteur
//! s'ouvre et que le dossier est retenu, et le protocole `neo-wallpaper` ne sert
//! que des images rangees sous ce dossier. Ouvrir le protocole `asset` aurait
//! donne a toute l'application un acces aux fichiers dont elle n'a pas besoin.

use image::{DynamicImage, ImageDecoder, ImageReader};
use serde::Serialize;
use std::collections::hash_map::DefaultHasher;
use std::collections::VecDeque;
use std::fs;
use std::hash::{Hash, Hasher};
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;
use tauri::http::{Request, Response, StatusCode};
use tauri::Manager;
use tauri_plugin_dialog::DialogExt;

pub const SCHEME: &str = "neo-wallpaper";

const FOLDER_FILE_NAME: &str = "wallpaper-folder.txt";
const THUMBS_DIRECTORY_NAME: &str = "wallpaper-thumbs";
const EXTENSIONS: [&str; 6] = ["jpg", "jpeg", "jfif", "png", "webp", "avif"];
const THUMB_WIDTH: u32 = 480;

/// Designer `C:\` par erreur ne doit pas parcourir tout le disque.
const MAX_IMAGES: usize = 2_000;
const MAX_ENTRIES: usize = 20_000;
const MAX_DEPTH: usize = 6;

/// Une photo 4K decodee pese plus de trente megaoctets : la galerie en demande
/// vingt d'un coup, on n'en decode jamais plus de quatre a la fois.
static DECODERS: [Mutex<()>; 4] = [Mutex::new(()), Mutex::new(()), Mutex::new(()), Mutex::new(())];
static NEXT_DECODER: AtomicUsize = AtomicUsize::new(0);

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WallpaperImageDto {
    /// Relatif au dossier, separe par des `/`.
    path: String,
    /// Change quand le fichier change : sert a ne pas relire une vieille vignette.
    version: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WallpaperFolderDto {
    folder: String,
    images: Vec<WallpaperImageDto>,
}

fn mime_of(path: &Path) -> Option<&'static str> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    if !EXTENSIONS.contains(&extension.as_str()) {
        return None;
    }
    Some(match extension.as_str() {
        "png" => "image/png",
        "webp" => "image/webp",
        "avif" => "image/avif",
        _ => "image/jpeg",
    })
}

fn modified_millis(meta: &fs::Metadata) -> u128 {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|elapsed| elapsed.as_millis())
        .unwrap_or(0)
}

/// Les images du dossier et de ses sous-dossiers, les plus recentes d'abord.
///
/// En largeur : si une limite coupe le parcours, c'est le fond de l'arbre qui
/// manque, pas les images posees a la racine. Les liens ne sont pas suivis, un
/// lien vers un parent tournerait en rond.
fn list_images(root: &Path) -> Vec<WallpaperImageDto> {
    let mut found: Vec<(u128, WallpaperImageDto)> = Vec::new();
    let mut pending = VecDeque::from([(root.to_path_buf(), 0usize)]);
    let mut seen = 0usize;

    'walk: while let Some((directory, depth)) = pending.pop_front() {
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > MAX_ENTRIES || found.len() >= MAX_IMAGES {
                break 'walk;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') || name.starts_with('$') {
                continue;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                if depth < MAX_DEPTH {
                    pending.push_back((path, depth + 1));
                }
                continue;
            }
            if !kind.is_file() || mime_of(&path).is_none() {
                continue;
            }
            let (Ok(relative), Ok(meta)) = (path.strip_prefix(root), entry.metadata()) else {
                continue;
            };
            let modified = modified_millis(&meta);
            found.push((
                modified,
                WallpaperImageDto {
                    path: super::normalized_relative(relative),
                    version: format!("{modified}-{}", meta.len()),
                },
            ));
        }
    }

    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.path.cmp(&b.1.path)));
    found.into_iter().map(|(_, image)| image).collect()
}

fn folder_file(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map(|directory| directory.join(FOLDER_FILE_NAME))
        .map_err(|error| error.to_string())
}

fn saved_folder(app: &tauri::AppHandle) -> Option<PathBuf> {
    let text = fs::read_to_string(folder_file(app).ok()?).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| PathBuf::from(text))
}

fn describe(folder: &Path) -> WallpaperFolderDto {
    WallpaperFolderDto {
        folder: folder.to_string_lossy().into_owned(),
        images: list_images(folder),
    }
}

#[tauri::command(async)]
pub fn wallpaper_folder(app: tauri::AppHandle) -> Option<WallpaperFolderDto> {
    saved_folder(&app).map(|folder| describe(&folder))
}

/// Ouvre le selecteur de dossiers et retient le choix. `None` : annule.
#[tauri::command(async)]
pub fn choose_wallpaper_folder(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    title: String,
) -> Result<Option<WallpaperFolderDto>, String> {
    let mut dialog = app.dialog().file().set_parent(&window).set_title(title);
    if let Some(current) = saved_folder(&app).filter(|folder| folder.is_dir()) {
        dialog = dialog.set_directory(current);
    }
    let Some(picked) = dialog.blocking_pick_folder() else {
        return Ok(None);
    };
    let folder = picked.into_path().map_err(|error| error.to_string())?;

    let target = folder_file(&app)?;
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    fs::write(&target, folder.to_string_lossy().as_bytes())
        .map_err(|error| format!("Unable to remember the wallpaper folder: {error}"))?;

    // Les vignettes de l'ancien dossier ne resserviront pas.
    if let Some(thumbs) = thumbs_directory(&app) {
        let _ = fs::remove_dir_all(thumbs);
    }
    Ok(Some(describe(&folder)))
}

#[tauri::command]
pub fn open_wallpaper_folder(app: tauri::AppHandle) -> Result<(), String> {
    let folder = saved_folder(&app)
        .filter(|folder| folder.is_dir())
        .ok_or_else(|| "The wallpaper folder does not exist.".to_string())?;
    super::hidden_command("explorer")
        .arg(&folder)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Unable to open '{}': {error}", folder.display()))
}

fn thumbs_directory(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path()
        .app_cache_dir()
        .ok()
        .map(|directory| directory.join(THUMBS_DIRECTORY_NAME))
}

/// `%C3%A9` vers `é`. `None` si l'echappement est casse ou n'est pas de l'UTF-8.
fn percent_decode(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let digits = std::str::from_utf8(bytes.get(at + 1..at + 3)?).ok()?;
            if !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
                return None;
            }
            out.push(u8::from_str_radix(digits, 16).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Le fichier demande par l'URL, s'il est bien une image sous le dossier.
fn requested_image(root: &Path, url_path: &str) -> Option<PathBuf> {
    let relative = percent_decode(url_path.strip_prefix('/').unwrap_or(url_path))?;
    let path = super::safe_join(root, &relative).ok()?;
    (mime_of(&path).is_some() && path.is_file()).then_some(path)
}

fn make_thumbnail(source: &Path) -> Result<Vec<u8>, String> {
    let mut decoder = ImageReader::open(source)
        .and_then(|reader| reader.with_guessed_format())
        .map_err(|error| error.to_string())?
        .into_decoder()
        .map_err(|error| error.to_string())?;
    // Une photo de telephone est souvent enregistree couchee, avec l'angle a part.
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut picture = DynamicImage::from_decoder(decoder).map_err(|error| error.to_string())?;
    picture.apply_orientation(orientation);
    if picture.width() > THUMB_WIDTH {
        picture = picture.thumbnail(THUMB_WIDTH, u32::MAX);
    }
    let mut out = std::io::Cursor::new(Vec::new());
    picture
        .to_rgb8()
        .write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 82))
        .map_err(|error| error.to_string())?;
    Ok(out.into_inner())
}

/// La vignette, prise dans le cache ou fabriquee une fois.
fn thumbnail(source: &Path, cache: Option<&Path>) -> Result<Vec<u8>, String> {
    let meta = fs::metadata(source).map_err(|error| error.to_string())?;
    let mut hasher = DefaultHasher::new();
    (source, modified_millis(&meta), meta.len()).hash(&mut hasher);
    let cached = cache.map(|directory| directory.join(format!("{:016x}.jpg", hasher.finish())));
    if let Some(bytes) = cached.as_ref().and_then(|path| fs::read(path).ok()) {
        return Ok(bytes);
    }

    let slot = NEXT_DECODER.fetch_add(1, Ordering::Relaxed) % DECODERS.len();
    let bytes = {
        let _turn = DECODERS[slot].lock().unwrap_or_else(|lock| lock.into_inner());
        make_thumbnail(source)?
    };
    if let Some(path) = cached {
        // Sans cache la galerie marche quand meme, elle est seulement plus lente.
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, &bytes);
    }
    Ok(bytes)
}

fn reply(status: StatusCode, mime: &str, cache: &str, body: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header("Content-Type", mime)
        .header("Cache-Control", cache)
        .header("X-Content-Type-Options", "nosniff")
        .body(body)
        .unwrap_or_default()
}

fn answer(root: &Path, cache: Option<&Path>, url_path: &str, query: &str) -> Response<Vec<u8>> {
    let missing = || reply(StatusCode::NOT_FOUND, "text/plain", "no-store", Vec::new());
    let Some(source) = requested_image(root, url_path) else {
        return missing();
    };
    let wants_thumb = query.split('&').any(|part| part == "thumb");
    if wants_thumb {
        // Illisible par `image` (l'AVIF, d'abord) ne veut pas dire illisible par
        // la WebView : l'original part a la place de la vignette.
        if let Ok(bytes) = thumbnail(&source, cache) {
            let versioned = query.split('&').any(|part| part.starts_with("v="));
            let lifetime = if versioned { "max-age=31536000, immutable" } else { "no-cache" };
            return reply(StatusCode::OK, "image/jpeg", lifetime, bytes);
        }
    }
    match (fs::read(&source), mime_of(&source)) {
        (Ok(bytes), Some(mime)) => reply(StatusCode::OK, mime, "no-cache", bytes),
        _ => missing(),
    }
}

/// Le protocole, sur un fil a part : decoder une photo figerait la fenetre.
pub fn serve(
    context: tauri::UriSchemeContext<'_, tauri::Wry>,
    request: Request<Vec<u8>>,
    responder: tauri::UriSchemeResponder,
) {
    let app = context.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let uri = request.uri();
        // Un fichier abime peut faire paniquer un decodeur : repondre quand meme,
        // sinon la case attendrait une reponse qui ne viendrait jamais.
        let response = std::panic::catch_unwind(AssertUnwindSafe(|| {
            let root = saved_folder(&app)?;
            let cache = thumbs_directory(&app);
            Some(answer(&root, cache.as_deref(), uri.path(), uri.query().unwrap_or("")))
        }))
        .ok()
        .flatten()
        .unwrap_or_else(|| reply(StatusCode::NOT_FOUND, "text/plain", "no-store", Vec::new()));
        responder.respond(response);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};
    use std::time::{Duration, SystemTime};

    fn photo(path: &Path, width: u32, height: u32, age_minutes: u64) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        RgbImage::from_pixel(width, height, Rgb([40, 90, 160])).save(path).unwrap();
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(age_minutes * 60))
            .unwrap();
    }

    fn paths(root: &Path) -> Vec<String> {
        list_images(root).into_iter().map(|image| image.path).collect()
    }

    #[test]
    fn lists_images_of_every_subfolder_newest_first() {
        let root = tempfile::tempdir().unwrap();
        photo(&root.path().join("vieux.jpg"), 4, 4, 60);
        photo(&root.path().join("Nature/Été/lac.PNG"), 4, 4, 1);
        photo(&root.path().join("Nature/foret.webp"), 4, 4, 30);
        photo(&root.path().join(".cache/cachee.jpg"), 4, 4, 0);
        fs::write(root.path().join("notes.txt"), "x").unwrap();

        assert_eq!(paths(root.path()), ["Nature/Été/lac.PNG", "Nature/foret.webp", "vieux.jpg"]);
    }

    #[test]
    fn a_missing_folder_lists_nothing() {
        assert!(paths(Path::new("Z:/nulle/part")).is_empty());
    }

    #[test]
    fn the_walk_stops_at_its_depth_limit() {
        let root = tempfile::tempdir().unwrap();
        let mut deep = root.path().to_path_buf();
        for level in 0..=MAX_DEPTH {
            deep = deep.join(level.to_string());
        }
        photo(&deep.join("perdue.jpg"), 4, 4, 0);
        photo(&deep.parent().unwrap().join("trouvee.jpg"), 4, 4, 0);

        let found = paths(root.path());
        assert_eq!(found.len(), 1);
        assert!(found[0].ends_with("trouvee.jpg"));
    }

    #[test]
    fn only_images_under_the_folder_are_served() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("fonds");
        photo(&root.join("é# 100%.jpg"), 4, 4, 0);
        photo(&base.path().join("dehors.jpg"), 4, 4, 0);
        fs::write(root.join("secret.txt"), "x").unwrap();

        assert!(requested_image(&root, "/%C3%A9%23%20100%25.jpg").is_some());
        assert!(requested_image(&root, "/..%2Fdehors.jpg").is_none());
        assert!(requested_image(&root, "/..%5Cdehors.jpg").is_none());
        let absolute = base.path().join("dehors.jpg").to_string_lossy().replace('\\', "%5C");
        assert!(requested_image(&root, &format!("/{absolute}")).is_none());
        assert!(requested_image(&root, "/secret.txt").is_none());
        assert!(requested_image(&root, "/absente.jpg").is_none());
        assert!(requested_image(&root, "/casse%zz.jpg").is_none());
    }

    #[test]
    fn a_thumbnail_is_small_keeps_its_shape_and_is_cached() {
        let root = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        photo(&root.path().join("grande.png"), 1920, 1080, 0);

        let response = answer(root.path(), Some(cache.path()), "/grande.png", "thumb&v=1");
        assert_eq!(response.status(), StatusCode::OK);
        let small = image::load_from_memory(response.body()).unwrap();
        assert_eq!((small.width(), small.height()), (480, 270));
        assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 1);
    }

    #[test]
    fn an_unreadable_image_falls_back_to_the_file_itself() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("photo.avif"), b"pas une image").unwrap();

        let response = answer(root.path(), None, "/photo.avif", "thumb");
        assert_eq!(response.headers()["Content-Type"], "image/avif");
        assert_eq!(response.body(), b"pas une image");
    }
}
