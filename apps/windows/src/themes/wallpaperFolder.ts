import { invoke } from "@tauri-apps/api/core";

export interface WallpaperFolderImage {
    /** Relatif au dossier, séparé par `/`. */
    path: string;
    /** Change quand le fichier change : sert de clé de cache à la vignette. */
    version: string;
}

export interface WallpaperFolder {
    folder: string;
    images: WallpaperFolderImage[];
}

const PREFIX = "folder:";
export const FOLDER_ORIGIN = "http://neo-wallpaper.localhost/";

export function isFolderWallpaper(id: unknown): id is `folder:${string}` {
    return (
        typeof id === "string" &&
        id.startsWith(PREFIX) &&
        id.length > PREFIX.length
    );
}

export function folderWallpaperId(path: string): `folder:${string}` {
    return `${PREFIX}${path}`;
}

/** Le chemin relatif porté par un identifiant de fond personnel. */
export function folderPathOf(id: string): string {
    return id.slice(PREFIX.length);
}

// encodeURIComponent laisse passer ' ( ) : ils casseraient un `url("...")` ou
// un attribut mal fermé, on les code aussi.
function encodePath(path: string): string {
    return encodeURIComponent(path).replace(
        /['()]/g,
        (c) => `%${c.charCodeAt(0).toString(16).toUpperCase()}`
    );
}

/** Même nom de fichier dans un autre dossier : sans ceci le cache de la vue web
 *  garderait l'ancienne image. Ajouté aux originaux seulement. */
let epoch = 0;

export function bumpFolderEpoch(): void {
    epoch += 1;
}

export function currentFolderEpoch(): number {
    return epoch;
}

export function folderImageUrl(path: string): string {
    return `${FOLDER_ORIGIN}${encodePath(path)}${epoch ? `?e=${epoch}` : ""}`;
}

export function folderThumbUrl(path: string, version?: string): string {
    return `${FOLDER_ORIGIN}${encodePath(path)}?thumb${
        version ? `&v=${encodeURIComponent(version)}` : ""
    }`;
}

export function isFolderUrl(url: string): boolean {
    return url.startsWith(FOLDER_ORIGIN);
}

/** La vignette d'une URL d'original de dossier. L'époque reste un `e` : passée en
 *  version, elle ferait garder la vignette en cache d'un lancement à l'autre. */
export function folderThumbOfUrl(url: string): string {
    const [base, query = ""] = url.split("?");
    const e = new URLSearchParams(query).get("e");
    return `${base}?thumb${e ? `&e=${e}` : ""}`;
}

export async function loadWallpaperFolder(): Promise<WallpaperFolder | null> {
    try {
        return (
            (await invoke<WallpaperFolder | null>("wallpaper_folder")) ?? null
        );
    } catch {
        return null;
    }
}

export async function chooseWallpaperFolder(
    title: string
): Promise<WallpaperFolder | null> {
    try {
        return (
            (await invoke<WallpaperFolder | null>("choose_wallpaper_folder", {
                title,
            })) ?? null
        );
    } catch {
        return null;
    }
}

export async function openWallpaperFolder(): Promise<void> {
    try {
        await invoke("open_wallpaper_folder");
    } catch {
        // Rien à faire : l'Explorateur ne s'est simplement pas ouvert.
    }
}
