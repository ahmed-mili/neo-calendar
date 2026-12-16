import { useEffect, useState } from "react";
import {
    ensureSelected,
    isReady,
    WALLPAPER_READY_EVENT,
} from "./wallpaperDownload";
import { isFolderUrl } from "./wallpaperFolder";

/**
 * Le fond choisi est-il là ? Sinon, aller le chercher.
 *
 * Rend `false` le temps qu'un fond absent revienne du réseau, pour que ce qui
 * peint le décor se rabatte sur celui du thème plutôt que de demander une image
 * qui n'existe pas encore et d'afficher un vide. Sur le bureau, où les images
 * sont livrées avec l'application, c'est toujours `true` du premier coup.
 */
export function useWallpaperReady(imageUrl: string | null): boolean {
    const folder = !!imageUrl && isFolderUrl(imageUrl);
    // Un fond personnel est lu sur place : vrai d'emblée (rien avant le premier
    // écran), puis faux si l'image est introuvable (disque absent, fichier
    // supprimé), avec un nouvel essai au retour sur la fenêtre.
    const [fileOk, setFileOk] = useState(true);

    useEffect(() => {
        if (!folder || !imageUrl) return;
        let alive = true;
        let missing = false;
        const settle = (found: boolean) => {
            if (!alive) return;
            missing = !found;
            setFileOk(found);
        };
        const probe = () => {
            const image = new Image();
            image.onload = () => settle(true);
            image.onerror = () => settle(false);
            image.src = imageUrl;
        };
        // Une image affichée n'est pas relue à chaque retour sur la fenêtre.
        const retry = () => {
            if (missing) probe();
        };
        setFileOk(true);
        probe();
        window.addEventListener("focus", retry);
        return () => {
            alive = false;
            window.removeEventListener("focus", retry);
        };
    }, [folder, imageUrl]);

    const [ready, setReady] = useState(() => isReady(imageUrl));

    useEffect(() => {
        const here = isReady(imageUrl);
        setReady(here);
        if (here) return;

        const onReady = () => setReady(isReady(imageUrl));
        window.addEventListener(WALLPAPER_READY_EVENT, onReady);
        ensureSelected(imageUrl);

        return () => {
            window.removeEventListener(WALLPAPER_READY_EVENT, onReady);
        };
    }, [imageUrl]);

    return folder ? fileOk : ready;
}
