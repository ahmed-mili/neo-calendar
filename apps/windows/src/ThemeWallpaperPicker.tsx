import React, { useCallback, useEffect, useState } from "react";
import {
    Check,
    ChevronRight,
    Download,
    FolderOpen,
    Loader2,
    RotateCcw,
} from "lucide-react";
import {
    currentWallpaperRuntime,
    getWallpaper,
    getWallpapersForRuntime,
    WallpaperCategory,
    WallpaperDefinition,
    WallpaperId,
    WALLPAPER_CATEGORIES,
    WALLPAPER_CATEGORY_LABELS,
} from "./themes/wallpapers";
import { creditByline, creditLine, isUnsplash } from "./themes/wallpaperCredit";
import {
    ensureWallpaper,
    fileNameOf,
    installedFiles,
    needsDownloading,
    thumbUrlOf,
} from "./themes/wallpaperDownload";
import {
    BatchProgress,
    batchNote,
    missingWallpapers,
} from "./themes/wallpaperBatch";
import { openDesktopExternalTarget as openExternalTarget } from "./platform/desktopCalendarStore";
import { SettingsDialog, SettingsToggleRow } from "./SettingsPrimitives";
import {
    loadAppearancePreferences,
    restoreWallpaperId,
} from "./themes/appearancePreferences";
import {
    bumpFolderEpoch,
    chooseWallpaperFolder,
    folderThumbUrl,
    folderWallpaperId,
    isFolderWallpaper,
    loadWallpaperFolder,
    openWallpaperFolder,
    type WallpaperFolder,
} from "./themes/wallpaperFolder";
import { t } from "../../../src/ui/i18n";

interface ThemeWallpaperPickerProps {
    value: WallpaperId;
    accent: string;
    surface: string;
    /** Applied the moment it is picked — there is nothing to confirm. */
    onChange: (value: WallpaperId) => void;
}

/**
 * La marque d'Unsplash, dessinée plutôt qu'écrite.
 *
 * Le tracé est celui du logo officiel (Simple Icons, `unsplash.svg`), posé en
 * SVG dans la page : une icône chargée depuis un serveur manquerait chez qui
 * n'a pas de réseau, ce qui est justement le moment où l'on parcourt ses fonds
 * déjà téléchargés. `aria-hidden` parce que la ligne à côté dit déjà tout : un
 * lecteur d'écran annoncerait « Unsplash » deux fois.
 */
function UnsplashMark() {
    return (
        <svg
            className="nc-wallpaper-option__mark"
            viewBox="0 0 24 24"
            width="11"
            height="11"
            fill="currentColor"
            aria-hidden="true"
            focusable="false"
        >
            <path d="M7.5 6.75V0h9v6.75h-9zm9 3.75H24V24H0V10.5h7.5v6.75h9V10.5z" />
        </svg>
    );
}

/** Une image qui peut manquer (fichier supprimé, disque absent, illisible) :
 *  sa case reste alors neutre au lieu d'afficher une icône d'image cassée. */
function ThumbImage({ src, className }: { src: string; className?: string }) {
    const [broken, setBroken] = useState(false);
    useEffect(() => setBroken(false), [src]);
    return broken ? (
        <span className={`${className ?? ""} nc-wallpaper-thumb--broken`} />
    ) : (
        <img
            className={className}
            src={src}
            alt=""
            loading="lazy"
            draggable={false}
            onError={() => setBroken(true)}
        />
    );
}

/** Une tuile de l'accueil : grande vignette, nom dessous, pastille si active. */
function WallpaperTile({
    label,
    active,
    onClick,
    children,
}: {
    label: string;
    active: boolean;
    onClick: () => void;
    children: React.ReactNode;
}) {
    return (
        <button
            type="button"
            className="nc-wallpaper-tile"
            aria-pressed={active}
            onClick={onClick}
        >
            <span className="nc-wallpaper-tile__thumb">
                {children}
                {active && (
                    <span className="nc-wallpaper-tile__badge">
                        <Check size={14} />
                    </span>
                )}
            </span>
            <span className="nc-wallpaper-tile__label">{label}</span>
        </button>
    );
}

/** Le nom d'un fichier du dossier, sans son extension. */
function imageName(path: string): string {
    const name = path.slice(path.lastIndexOf("/") + 1);
    const dot = name.lastIndexOf(".");
    return dot > 0 ? name.slice(0, dot) : name;
}

function WallpaperPreview({
    wallpaper,
    accent,
    surface,
    className = "",
}: {
    wallpaper: WallpaperDefinition;
    accent: string;
    surface: string;
    className?: string;
}) {
    // La vignette, jamais la pleine résolution : à 23 Ko pièce, parcourir la
    // liste coûte quelques centaines de kilo-octets au lieu de dix mégaoctets,
    // et surtout la vignette est là même quand l'original ne l'est pas encore.
    const style: React.CSSProperties =
        wallpaper.previewStyle === "image" && wallpaper.imageUrl
            ? { backgroundImage: `url("${thumbUrlOf(wallpaper.imageUrl)}")` }
            : wallpaper.previewStyle === "theme"
            ? {
                  backgroundImage: `radial-gradient(circle at 72% 25%, ${accent}99, transparent 42%), linear-gradient(145deg, ${surface}, color-mix(in srgb, ${surface} 68%, ${accent}))`,
              }
            : { background: surface };

    return (
        <span
            className={[
                "nc-wallpaper-preview",
                `nc-wallpaper-preview--${wallpaper.previewStyle}`,
                className,
            ]
                .filter(Boolean)
                .join(" ")}
            style={style}
            aria-hidden="true"
        />
    );
}

export default function ThemeWallpaperPicker({
    value,
    accent,
    surface,
    onChange,
}: ThemeWallpaperPickerProps) {
    const [open, setOpen] = useState(false);
    const current = getWallpaper(value);

    // Sur Android la galerie reste directe (fonds téléchargés, « Aucun ») ; le
    // menu à deux tuiles est celui du bureau.
    const desktop = currentWallpaperRuntime() !== "android";
    const [view, setView] = useState<"home" | "builtin" | "folder">("home");
    /** `undefined` : pas encore lu ; `null` : aucun dossier choisi. */
    const [folder, setFolder] = useState<WallpaperFolder | null | undefined>(
        undefined
    );

    // La liste n'est demandée qu'à l'ouverture, jamais au démarrage, et relue à
    // chaque ouverture : le dossier appartient à l'utilisateur.
    useEffect(() => {
        if (!open || !desktop) return;
        setView("home");
        let alive = true;
        void loadWallpaperFolder().then((result) => alive && setFolder(result));
        return () => {
            alive = false;
        };
    }, [open, desktop]);

    useEffect(() => {
        if (!open || !desktop || view !== "folder") return;
        let alive = true;
        void loadWallpaperFolder().then((result) => alive && setFolder(result));
        return () => {
            alive = false;
        };
    }, [open, desktop, view]);

    const enabled = value !== "none";

    // Sur Android les pleines résolutions ne sont plus dans l'APK : elles vivent
    // dans le dossier de données, et n'y arrivent que quand on les choisit.
    const remote = needsDownloading();
    const [installed, setInstalled] = useState<Set<string>>(installedFiles);
    const [busy, setBusy] = useState<WallpaperId | null>(null);
    const [failed, setFailed] = useState<WallpaperId | null>(null);
    /** Où en est le téléchargement de tout ce qui manque, quand il tourne. */
    const [batch, setBatch] = useState<BatchProgress | null>(null);

    // Le dossier appartient à l'utilisateur et survit à l'application : le
    // relire à chaque ouverture plutôt que de croire une liste d'une autre fois.
    useEffect(() => {
        if (open) setInstalled(installedFiles());
    }, [open]);

    // Only what this screen can actually show. A landscape photo cropped to a
    // phone is a strip of its middle; a portrait one on a desktop is two bars.
    const runtime = currentWallpaperRuntime();
    // Sur le bureau « Aucun » est l'interrupteur, plus une tuile.
    const wallpapers = getWallpapersForRuntime(runtime).filter(
        (wallpaper) => !desktop || wallpaper.id !== "none"
    );

    // The catalogue outgrew a flat list — a category strip narrows it back
    // down. Only categories actually represented for this runtime are
    // offered, and non-photo entries (the theme's own default, "None") have
    // no category to match, so they stay in the list under any filter: they
    // are always a valid choice, not one more landscape to sort.
    const [categoryFilter, setCategoryFilter] = useState<
        WallpaperCategory | "all"
    >("all");
    const availableCategories = WALLPAPER_CATEGORIES.filter((category) =>
        wallpapers.some((wallpaper) => wallpaper.category === category)
    );
    const visibleWallpapers = wallpapers.filter(
        (wallpaper) =>
            categoryFilter === "all" ||
            !wallpaper.category ||
            wallpaper.category === categoryFilter
    );

    /*
     * Le meme dialogue centre sur les deux plateformes.
     *
     * Sur ordinateur c'etait un menu ancre sous le champ, porte sur le `body`
     * en `position: fixed`. Trois calculs pour une grille d'images : se recaler
     * a chaque defilement du panneau, tenir dans un dialogue qui n'est pas son
     * parent, et basculer au-dessus du champ quand le bas manque. Il debordait
     * malgre tout sous le panneau, et une grille de vignettes demande de la
     * place, pas un ruban cale sous une ligne.
     *
     * Le dialogue centre n'a aucun de ces problemes : il porte deja son voile,
     * sa sortie au clic dehors et sa touche Echap (`SettingsDialog`), et il
     * prend la largeur qu'il lui faut au milieu de l'ecran.
     */

    /** Ce fond est-il à aller chercher avant de pouvoir être appliqué ? */
    const missing = useCallback(
        (wallpaper: WallpaperDefinition) =>
            remote &&
            !!wallpaper.imageUrl &&
            !installed.has(fileNameOf(wallpaper.imageUrl)),
        [remote, installed]
    );

    /**
     * Choisir un fond, en le téléchargeant d'abord s'il n'est pas là.
     *
     * L'appliquer avant qu'il soit arrivé donnerait un fond vide le temps du
     * transfert, puis l'image d'un coup : on attend, et on le dit.
     */
    const pick = useCallback(
        async (wallpaper: WallpaperDefinition) => {
            if (busy) return;
            if (!wallpaper.imageUrl || !missing(wallpaper)) {
                onChange(wallpaper.id);
                if (!desktop) setOpen(false);
                return;
            }

            setFailed(null);
            setBusy(wallpaper.id);
            try {
                await ensureWallpaper(wallpaper.imageUrl);
                setInstalled(installedFiles());
                onChange(wallpaper.id);
                if (!desktop) setOpen(false);
            } catch {
                // Un nouvel appui relance : l'échec est presque toujours le
                // réseau, et redemander est la seule chose à faire.
                setFailed(wallpaper.id);
            } finally {
                setBusy(null);
            }
        },
        [busy, missing, onChange, desktop]
    );

    /**
     * Tout ramener d'un coup.
     *
     * Les pleines résolutions arrivent quand on choisit un fond, ce qui va bien
     * à qui en veut un et mal à qui installe l'application : choisir, attendre,
     * rouvrir le menu, recommencer, autant de fois qu'il y a de photos. Un seul
     * appui, et l'on regarde ailleurs.
     *
     * Une par une, et non toutes ensemble : sur une connexion de téléphone cela
     * n'irait pas plus vite, et le compteur ne voudrait plus rien dire. Un
     * échec au milieu n'arrête rien — une photo sur neuf n'est pas une raison
     * d'abandonner les huit autres — il est compté et dit à la fin.
     */
    const fetchAll = useCallback(async () => {
        if (busy || batch) return;
        const pending = missingWallpapers(wallpapers, installed, fileNameOf);
        if (!pending.length) return;

        setFailed(null);
        let failures = 0;
        setBatch({ done: 0, total: pending.length, failed: 0 });
        for (const [index, wallpaper] of pending.entries()) {
            try {
                await ensureWallpaper(wallpaper.imageUrl!);
            } catch {
                failures += 1;
            }
            setInstalled(installedFiles());
            setBatch({
                done: index + 1,
                total: pending.length,
                failed: failures,
            });
        }
        // Rien à dire de plus quand tout est arrivé : la ligne disparaît.
        if (!failures) setBatch(null);
    }, [batch, busy, installed, wallpapers]);

    const pending = remote
        ? missingWallpapers(wallpapers, installed, fileNameOf)
        : [];
    const note = batchNote(batch, pending.length);
    const running = !!batch && batch.done < batch.total;

    /* En tête de liste, parce que c'est ce qu'on fait AVANT de choisir. */
    const fetchAllRow = note ? (
        <button
            key="nc-wallpaper-fetch-all"
            type="button"
            className="nc-wallpaper-option nc-wallpaper-option--all"
            disabled={!!busy || running}
            aria-busy={running || undefined}
            onClick={() => void fetchAll()}
        >
            <span className="nc-wallpaper-option__text">
                <span className="nc-wallpaper-option__label">{note}</span>
            </span>
            {running ? (
                <Loader2 size={18} className="nc-wallpaper-option__spin" />
            ) : (
                <Download size={16} className="nc-wallpaper-option__get" />
            )}
        </button>
    ) : null;

    const categoryFilterRow =
        availableCategories.length > 1 ? (
            <div className="nc-wallpaper-categories" role="tablist">
                <button
                    type="button"
                    role="tab"
                    aria-selected={categoryFilter === "all"}
                    className={`nc-wallpaper-category${
                        categoryFilter === "all" ? " nc-active" : ""
                    }`}
                    onClick={() => setCategoryFilter("all")}
                >
                    {t("All")}
                </button>
                {availableCategories.map((category) => (
                    <button
                        key={category}
                        type="button"
                        role="tab"
                        aria-selected={categoryFilter === category}
                        className={`nc-wallpaper-category${
                            categoryFilter === category ? " nc-active" : ""
                        }`}
                        onClick={() => setCategoryFilter(category)}
                    >
                        {WALLPAPER_CATEGORY_LABELS[category]}
                    </button>
                ))}
            </div>
        ) : null;

    const options = visibleWallpapers.map((wallpaper) => {
        const downloading = busy === wallpaper.id;
        const retry = failed === wallpaper.id;
        const selected = wallpaper.id === value;
        const credit = wallpaper.credit;
        // Quand la marque est dessinée à côté, le nom suffit : « Photo de X ».
        const marked = isUnsplash(credit);
        const creditLabel = marked ? creditByline(credit) : creditLine(credit);
        const creditUrl = credit?.url;
        // Ce qu'annonce un lecteur d'écran reste complet, marque comprise :
        // le logo, lui, ne se lit pas.
        const creditSpoken = creditLine(credit);

        return (
            <button
                key={wallpaper.id}
                type="button"
                role="option"
                aria-selected={selected}
                aria-busy={downloading || undefined}
                disabled={!!busy && !downloading}
                className="nc-wallpaper-option"
                onClick={() => void pick(wallpaper)}
            >
                <WallpaperPreview
                    wallpaper={wallpaper}
                    accent={accent}
                    surface={surface}
                    className="nc-wallpaper-option__image"
                />
                <span className="nc-wallpaper-option__text">
                    <span className="nc-wallpaper-option__label">
                        {wallpaper.label}
                    </span>
                    {creditLabel &&
                        (creditUrl ? (
                            /* Cet élément cliquable évite un lien imbriqué
                               dans le bouton, qui serait du HTML invalide et
                               dont le clic serait avalé. Le sortir du bouton
                               casserait la liste — ce bouton EST l'option de la
                               listbox — donc il reste dedans, et arrête le clic
                               pour ouvrir la source sans choisir le fond au
                               passage. */
                            <span
                                className="nc-wallpaper-option__credit nc-wallpaper-option__credit--link"
                                role="link"
                                tabIndex={0}
                                aria-label={`Voir l'original — ${creditSpoken}`}
                                onClick={(event) => {
                                    event.stopPropagation();
                                    void openExternalTarget(creditUrl);
                                }}
                                onKeyDown={(event) => {
                                    if (
                                        event.key !== "Enter" &&
                                        event.key !== " "
                                    )
                                        return;
                                    event.preventDefault();
                                    event.stopPropagation();
                                    void openExternalTarget(creditUrl);
                                }}
                            >
                                {marked && <UnsplashMark />}
                                <span className="nc-wallpaper-option__credit-text">
                                    {creditLabel}
                                </span>
                            </span>
                        ) : (
                            <span className="nc-wallpaper-option__credit">
                                {marked && <UnsplashMark />}
                                <span className="nc-wallpaper-option__credit-text">
                                    {creditLabel}
                                </span>
                            </span>
                        ))}
                    {downloading && (
                        <span className="nc-wallpaper-option__note">
                            Téléchargement…
                        </span>
                    )}
                    {retry && !downloading && (
                        <span className="nc-wallpaper-option__note nc-wallpaper-option__note--failed">
                            Téléchargement impossible — appuyez pour réessayer
                        </span>
                    )}
                    {!downloading && !retry && missing(wallpaper) && (
                        <span className="nc-wallpaper-option__note">
                            À télécharger
                        </span>
                    )}
                </span>
                {downloading ? (
                    <Loader2 size={18} className="nc-wallpaper-option__spin" />
                ) : retry ? (
                    <RotateCcw
                        size={18}
                        className="nc-wallpaper-option__failed"
                    />
                ) : selected ? (
                    <Check size={18} className="nc-wallpaper-option__check" />
                ) : missing(wallpaper) ? (
                    <Download size={16} className="nc-wallpaper-option__get" />
                ) : null}
            </button>
        );
    });

    const builtinName = t("Neo Calendar backgrounds");
    const ownName = t("Use your own background");
    const dialogTitle =
        !desktop || view === "home"
            ? t("Wallpapers")
            : view === "builtin"
            ? builtinName
            : ownName;

    const turnOn = () =>
        onChange(restoreWallpaperId(loadAppearancePreferences()));
    const ownActive = enabled && isFolderWallpaper(value);
    const builtinActive = enabled && !isFolderWallpaper(value);
    // Vignette de la tuile « Neo Calendar » : le fond intégré en vigueur, sinon
    // une belle photo du catalogue.
    const builtinShown =
        builtinActive && current.imageUrl
            ? current
            : getWallpaper("panorama-valley");
    const ownThumb = isFolderWallpaper(value)
        ? thumbUrlOf(current.imageUrl ?? "")
        : folder?.images[0]
        ? folderThumbUrl(folder.images[0].path, folder.images[0].version)
        : null;

    const homeView = (
        <div className="nc-wallpaper-home">
            <div className="nc-wallpaper-home__card">
                <SettingsToggleRow
                    label={t("Show a background image")}
                    checked={enabled}
                    onChange={(next) => (next ? turnOn() : onChange("none"))}
                />
            </div>
            <div
                className={`nc-wallpaper-home__tiles${
                    enabled ? "" : " nc-wallpaper-home__tiles--off"
                }`}
            >
                <WallpaperTile
                    label={builtinName}
                    active={builtinActive}
                    onClick={() => setView("builtin")}
                >
                    <ThumbImage
                        src={thumbUrlOf(builtinShown.imageUrl ?? "")}
                        className="nc-wallpaper-tile__img"
                    />
                </WallpaperTile>
                <WallpaperTile
                    label={ownName}
                    active={ownActive}
                    onClick={() => setView("folder")}
                >
                    {ownThumb ? (
                        <ThumbImage
                            src={ownThumb}
                            className="nc-wallpaper-tile__img"
                        />
                    ) : (
                        <span className="nc-wallpaper-tile__empty">
                            <FolderOpen size={32} />
                        </span>
                    )}
                </WallpaperTile>
            </div>
        </div>
    );

    const changeFolder = async () => {
        const chosen = await chooseWallpaperFolder(
            t("Choose a wallpaper folder")
        );
        if (!chosen) return;
        // Même nom de fichier dans un autre dossier : on invalide le cache des
        // originaux, puis on rappelle onChange pour relire l'image affichée.
        bumpFolderEpoch();
        setFolder(chosen);
        onChange(value);
    };

    const folderView = (
        <div className="nc-wallpaper-home">
            {folder === undefined ? null : folder === null ? (
                <div className="nc-wallpaper-grid">
                    <button
                        type="button"
                        className="nc-wallpaper-pick"
                        onClick={() => void changeFolder()}
                    >
                        <FolderOpen size={28} />
                        <span>{t("Choose a folder")}</span>
                    </button>
                </div>
            ) : (
                <>
                    <div className="nc-wallpaper-home__card nc-wallpaper-folder">
                        <div className="nc-wallpaper-folder__info">
                            <span
                                className="nc-wallpaper-folder__path"
                                title={folder.folder}
                            >
                                {folder.folder}
                            </span>
                            <span className="nc-wallpaper-folder__count">
                                {folder.images.length === 1
                                    ? t("1 image")
                                    : `${folder.images.length} ${t(
                                          "Folder images count"
                                      )}`}
                            </span>
                        </div>
                        <button
                            type="button"
                            className="nc-wallpaper-folder__button"
                            onClick={() => void changeFolder()}
                        >
                            {t("Change folder")}
                        </button>
                        <button
                            type="button"
                            className="nc-wallpaper-folder__button"
                            onClick={() => void openWallpaperFolder()}
                        >
                            {t("Open folder")}
                        </button>
                    </div>
                    {folder.images.length === 0 ? (
                        <p className="nc-wallpaper-folder__empty">
                            {t("No image in this folder")}
                        </p>
                    ) : (
                        <div
                            className="nc-wallpaper-grid"
                            role="listbox"
                            aria-label={ownName}
                        >
                            {folder.images.map((image) => {
                                const id = folderWallpaperId(image.path);
                                const selected = enabled && value === id;
                                return (
                                    <button
                                        key={image.path}
                                        type="button"
                                        role="option"
                                        aria-selected={selected}
                                        aria-label={imageName(image.path)}
                                        title={image.path}
                                        className="nc-wallpaper-cell"
                                        onClick={() => onChange(id)}
                                    >
                                        <ThumbImage
                                            src={folderThumbUrl(
                                                image.path,
                                                image.version
                                            )}
                                            className="nc-wallpaper-cell__img"
                                        />
                                        {selected && (
                                            <span className="nc-wallpaper-tile__badge">
                                                <Check size={14} />
                                            </span>
                                        )}
                                    </button>
                                );
                            })}
                        </div>
                    )}
                </>
            )}
        </div>
    );

    return (
        <>
            {/* Une ligne de réglage comme les autres : la vignette du fond
                choisi tient la place de l'icône, et son nom celle de la
                valeur. */}
            <button
                className="nc-set-row nc-set-row--action"
                type="button"
                aria-haspopup="dialog"
                aria-expanded={open}
                onClick={() => setOpen((currentOpen) => !currentOpen)}
            >
                <span className="nc-set-row__icon nc-set-row__icon--thumb">
                    <WallpaperPreview
                        wallpaper={current}
                        accent={accent}
                        surface={surface}
                        className="nc-set-row__thumb"
                    />
                </span>
                <span className="nc-set-row__label">{t("Wallpaper")}</span>
                <span className="nc-set-row__value">{current.label}</span>
                <span className="nc-set-row__trailing">
                    <ChevronRight size={18} />
                </span>
            </button>

            {open && (
                <SettingsDialog
                    title={dialogTitle}
                    showClose={desktop}
                    onBack={
                        desktop && view !== "home"
                            ? () => setView("home")
                            : undefined
                    }
                    onClose={() => {
                        // Fermer pendant un téléchargement laisserait
                        // l'utilisateur sans rien à regarder alors que quelque
                        // chose se passe.
                        if (!busy && !running) setOpen(false);
                    }}
                >
                    {desktop && view === "home" && homeView}
                    {desktop && view === "folder" && folderView}
                    {(!desktop || view === "builtin") && (
                        <div
                            className="nc-wallpaper-options"
                            role="listbox"
                            aria-label={t("Wallpapers")}
                        >
                            {categoryFilterRow}
                            {fetchAllRow}
                            {options}
                        </div>
                    )}
                </SettingsDialog>
            )}
        </>
    );
}
