jest.mock("@tauri-apps/api/core", () => ({ invoke: jest.fn() }), {
    virtual: true,
});

import { invoke } from "@tauri-apps/api/core";
import {
    bumpFolderEpoch,
    chooseWallpaperFolder,
    folderImageUrl,
    folderThumbUrl,
    folderWallpaperId,
    isFolderWallpaper,
    loadWallpaperFolder,
    openWallpaperFolder,
} from "./wallpaperFolder";
import { thumbUrlOf } from "./wallpaperDownload";
import { getWallpaper, isWallpaperId } from "./wallpapers";

const mockInvoke = invoke as jest.Mock;
const ORIGIN = "http://neo-wallpaper.localhost/";

describe("fond personnel : identifiants", () => {
    it("reconnaît folder: suivi d'un chemin non vide", () => {
        expect(isFolderWallpaper("folder:Nature/lac.jpg")).toBe(true);
        expect(isFolderWallpaper("folder:")).toBe(false);
        expect(isFolderWallpaper("none")).toBe(false);
        expect(isFolderWallpaper(undefined)).toBe(false);
        expect(isWallpaperId("folder:Nature/lac.jpg")).toBe(true);
        expect(isWallpaperId("folder:")).toBe(false);
        expect(folderWallpaperId("a/b.png")).toBe("folder:a/b.png");
    });

    it("décrit un fond personnel : nom sans extension, image, sans crédit", () => {
        const wallpaper = getWallpaper("folder:Nature/lac.jpg");
        expect(wallpaper.id).toBe("folder:Nature/lac.jpg");
        expect(wallpaper.label).toBe("lac");
        expect(wallpaper.previewStyle).toBe("image");
        expect(wallpaper.credit).toBeUndefined();
        expect(wallpaper.imageUrl).toBe(
            `${ORIGIN}${encodeURIComponent("Nature/lac.jpg")}`
        );
    });
});

describe("fond personnel : URL", () => {
    it("échappe espaces, accents, # % et aussi ' ( )", () => {
        const path = "Été/a b#c%d'e(f).jpg";
        const url = folderImageUrl(path);
        expect(url.startsWith(ORIGIN)).toBe(true);
        expect(url).not.toMatch(/['()# ]/);
        expect(decodeURIComponent(url.slice(ORIGIN.length))).toBe(path);
        expect(url).toContain("%27");
        expect(url).toContain("%28");
        expect(url).toContain("%29");
    });

    it("ajoute ?thumb, puis &v= quand la version est connue", () => {
        expect(folderThumbUrl("a.jpg")).toBe(`${ORIGIN}a.jpg?thumb`);
        expect(folderThumbUrl("a.jpg", "123-45")).toBe(
            `${ORIGIN}a.jpg?thumb&v=123-45`
        );
    });

    it("thumbUrlOf rend la vignette d'une URL de dossier", () => {
        expect(thumbUrlOf(folderImageUrl("a b.jpg"))).toBe(
            `${ORIGIN}a%20b.jpg?thumb`
        );
        expect(thumbUrlOf("/themes/neo-wallpapers/x.jpg")).toBe(
            "/themes/neo-wallpapers/thumbs/x.jpg"
        );
    });

    it("bumpFolderEpoch change les originaux et pas leur chemin", () => {
        const before = folderImageUrl("a.jpg");
        bumpFolderEpoch();
        const after = folderImageUrl("a.jpg");
        expect(after).not.toBe(before);
        expect(after).toMatch(
            /^http:\/\/neo-wallpaper\.localhost\/a\.jpg\?e=\d+$/
        );
        // la vignette d'une URL de l'époque reste une vignette valide
        expect(thumbUrlOf(after)).toMatch(
            /^http:\/\/neo-wallpaper\.localhost\/a\.jpg\?thumb&v=\d+$/
        );
    });
});

describe("fond personnel : appels natifs", () => {
    beforeEach(() => mockInvoke.mockReset());

    it("relaie les trois commandes", async () => {
        const folder = { folder: "C:/Images", images: [] };
        mockInvoke.mockResolvedValue(folder);
        await expect(loadWallpaperFolder()).resolves.toBe(folder);
        await expect(chooseWallpaperFolder("Titre")).resolves.toBe(folder);
        expect(mockInvoke).toHaveBeenCalledWith("choose_wallpaper_folder", {
            title: "Titre",
        });
        await openWallpaperFolder();
        expect(mockInvoke.mock.calls.map((call) => call[0])).toEqual([
            "wallpaper_folder",
            "choose_wallpaper_folder",
            "open_wallpaper_folder",
        ]);
    });

    it("rend null quand l'appel échoue", async () => {
        mockInvoke.mockRejectedValue(new Error("boom"));
        await expect(loadWallpaperFolder()).resolves.toBeNull();
    });
});
