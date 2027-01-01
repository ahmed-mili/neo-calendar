/** @jest-environment jsdom */
import * as React from "react";
import * as ReactDOM from "react-dom";
import { act } from "react-dom/test-utils";

jest.mock("@tauri-apps/api/core", () => ({ invoke: jest.fn() }), {
    virtual: true,
});
jest.mock("./platform/desktopCalendarStore", () => ({
    openDesktopExternalTarget: jest.fn(),
}));

import { invoke } from "@tauri-apps/api/core";
import ThemeWallpaperPicker from "./ThemeWallpaperPicker";
import { applyLanguage } from "../../../src/ui/i18n";

const mockInvoke = invoke as jest.Mock;
const FOLDER = {
    folder: "C:/Images",
    images: [
        { path: "Nature/lac é.jpg", version: "1-2" },
        { path: "b.png", version: "3-4" },
    ],
};

describe("ThemeWallpaperPicker (bureau)", () => {
    let host: HTMLDivElement;
    let onChange: jest.Mock;
    let answers: Record<string, unknown>;

    beforeEach(() => {
        applyLanguage("fr");
        delete (window as { NeoAndroid?: unknown }).NeoAndroid;
        window.localStorage.clear();
        answers = { wallpaper_folder: FOLDER, choose_wallpaper_folder: FOLDER };
        mockInvoke.mockReset();
        mockInvoke.mockImplementation((name: string) =>
            Promise.resolve(answers[name] ?? null)
        );
        onChange = jest.fn();
        host = document.createElement("div");
        document.body.appendChild(host);
    });
    afterEach(() => {
        act(() => {
            ReactDOM.unmountComponentAtNode(host);
        });
        host.remove();
    });

    const render = (value: string) =>
        act(() => {
            ReactDOM.render(
                <ThemeWallpaperPicker
                    value={value as never}
                    accent="#88aaff"
                    surface="#101018"
                    onChange={onChange}
                />,
                host
            );
        });
    const flush = () => act(async () => {});
    const open = async (value = "panorama-valley") => {
        render(value);
        act(() => host.querySelector<HTMLElement>("button")!.click());
        await flush();
    };
    const byText = (text: string) =>
        Array.from(document.querySelectorAll<HTMLElement>("button")).find((b) =>
            b.textContent?.includes(text)
        )!;
    const escape = () =>
        act(() => {
            window.dispatchEvent(
                new KeyboardEvent("keydown", { key: "Escape", bubbles: true })
            );
        });

    it("ne touche pas au dossier avant l'ouverture, puis le lit une fois ouvert", async () => {
        render("panorama-valley");
        await flush();
        expect(mockInvoke).not.toHaveBeenCalled();
        act(() => host.querySelector<HTMLElement>("button")!.click());
        await flush();
        expect(mockInvoke).toHaveBeenCalledWith("wallpaper_folder");
    });

    it("l'accueil : un interrupteur et deux tuiles, rien d'autre", async () => {
        await open();
        const dialog = document.querySelector(".nc-choice-dialog")!;
        expect(dialog.querySelector('[role="switch"]')).not.toBeNull();
        const tiles = dialog.querySelectorAll(".nc-wallpaper-tile");
        expect(tiles).toHaveLength(2);
        expect(tiles[0].textContent).toContain("Arrière-plans de Neo Calendar");
        expect(tiles[1].textContent).toContain(
            "Utiliser votre propre arrière-plan"
        );
        expect(tiles[0].getAttribute("aria-pressed")).toBe("true");
        expect(tiles[1].getAttribute("aria-pressed")).toBe("false");
        expect(dialog.querySelector(".nc-choice-dialog__close")).not.toBeNull();
    });

    it("la tuile personnelle montre la première image du dossier", async () => {
        await open();
        const img = document.querySelectorAll(".nc-wallpaper-tile img")[1];
        expect(img.getAttribute("src")).toBe(
            "http://neo-wallpaper.localhost/Nature%2Flac%20%C3%A9.jpg?thumb&v=1-2"
        );
    });

    it("l'interrupteur éteint met none, les tuiles s'estompent, un fond rallume", async () => {
        await open("panorama-valley");
        act(() =>
            document.querySelector<HTMLElement>('[role="switch"]')!.click()
        );
        expect(onChange).toHaveBeenLastCalledWith("none");

        act(() => {
            ReactDOM.unmountComponentAtNode(host);
        });
        await open("none");
        expect(
            document.querySelector(".nc-wallpaper-home__tiles--off")
        ).not.toBeNull();
        expect(
            document.querySelectorAll(".nc-wallpaper-tile[aria-pressed='true']")
        ).toHaveLength(0);
        act(() => byText("Arrière-plans de Neo Calendar").click());
        const option = document.querySelector<HTMLElement>('[role="option"]')!;
        act(() => option.click());
        expect(onChange.mock.calls.pop()![0]).not.toBe("none");
    });

    it("rallumer rend le dernier fond retenu", async () => {
        window.localStorage.setItem(
            "neo-calendar.appearance",
            JSON.stringify({
                wallpaperId: "none",
                previousWallpaperId: "golden-summit",
            })
        );
        await open("none");
        act(() =>
            document.querySelector<HTMLElement>('[role="switch"]')!.click()
        );
        expect(onChange).toHaveBeenLastCalledWith("golden-summit");
    });

    it("la galerie intégrée n'a ni « Aucun » ni photo retirée ; Échap revient", async () => {
        await open();
        act(() => byText("Arrière-plans de Neo Calendar").click());
        const labels = Array.from(
            document.querySelectorAll('[role="option"]')
        ).map((o) => o.textContent);
        expect(labels.some((l) => l!.includes("Aucun"))).toBe(false);
        expect(labels.some((l) => l!.includes("Baleine"))).toBe(false);
        expect(labels.some((l) => l!.includes("Vallée panoramique"))).toBe(
            true
        );
        expect(
            document.querySelector(".nc-choice-dialog__back")
        ).not.toBeNull();
        escape();
        expect(document.querySelectorAll(".nc-wallpaper-tile")).toHaveLength(2);
        escape();
        expect(document.querySelector(".nc-choice-dialog")).toBeNull();
    });

    it("la croix ferme, et Échap sur l'accueil ferme", async () => {
        await open();
        act(() =>
            document
                .querySelector<HTMLElement>(".nc-choice-dialog__close")!
                .click()
        );
        expect(document.querySelector(".nc-choice-dialog")).toBeNull();
        await open();
        escape();
        expect(document.querySelector(".nc-choice-dialog")).toBeNull();
    });

    it("sous-page dossier : chemin, nombre, boutons et grille d'images paresseuses", async () => {
        await open();
        act(() => byText("Utiliser votre propre arrière-plan").click());
        await flush();
        const dialog = document.querySelector(".nc-choice-dialog")!;
        expect(dialog.textContent).toContain("C:/Images");
        expect(dialog.textContent).toContain("2 images");
        expect(byText("Changer de dossier")).toBeDefined();
        const imgs = dialog.querySelectorAll(".nc-wallpaper-cell img");
        expect(imgs).toHaveLength(2);
        imgs.forEach((img) => expect(img.getAttribute("loading")).toBe("lazy"));
        act(() => byText("Ouvrir le dossier").click());
        expect(mockInvoke).toHaveBeenCalledWith("open_wallpaper_folder");
        act(() =>
            dialog
                .querySelectorAll<HTMLElement>(".nc-wallpaper-cell")[0]
                .click()
        );
        expect(onChange).toHaveBeenLastCalledWith("folder:Nature/lac é.jpg");
    });

    it("une image illisible laisse une case neutre", async () => {
        await open();
        act(() => byText("Utiliser votre propre arrière-plan").click());
        await flush();
        const img = document.querySelector(".nc-wallpaper-cell img")!;
        act(() => {
            img.dispatchEvent(new Event("error"));
        });
        expect(
            document.querySelectorAll(
                ".nc-wallpaper-cell .nc-wallpaper-tile__empty"
            )
        ).toHaveLength(1);
        expect(
            document.querySelectorAll(".nc-wallpaper-cell img")
        ).toHaveLength(1);
    });

    it("sans dossier : « Choisir un dossier » ; le choix rappelle onChange avec la même valeur", async () => {
        answers.wallpaper_folder = null;
        await open("panorama-valley");
        act(() => byText("Utiliser votre propre arrière-plan").click());
        await flush();
        act(() => byText("Choisir un dossier").click());
        await flush();
        expect(mockInvoke).toHaveBeenCalledWith("choose_wallpaper_folder", {
            title: "Choisir un dossier de fonds d'écran",
        });
        expect(onChange).toHaveBeenCalledWith("panorama-valley");
        expect(document.querySelectorAll(".nc-wallpaper-cell")).toHaveLength(2);
    });

    it("dossier vide ou supprimé : message et bouton Changer de dossier", async () => {
        answers.wallpaper_folder = { folder: "C:/Vide", images: [] };
        await open();
        act(() => byText("Utiliser votre propre arrière-plan").click());
        await flush();
        const dialog = document.querySelector(".nc-choice-dialog")!;
        expect(dialog.textContent).toContain("Aucune image dans ce dossier");
        expect(byText("Changer de dossier")).toBeDefined();
    });
});

describe("ThemeWallpaperPicker (Android)", () => {
    it("garde la galerie directe, « Aucun » compris", () => {
        mockInvoke.mockClear();
        (window as { NeoAndroid?: unknown }).NeoAndroid = {};
        const host = document.createElement("div");
        document.body.appendChild(host);
        act(() => {
            ReactDOM.render(
                <ThemeWallpaperPicker
                    value={"none"}
                    accent="#fff"
                    surface="#000"
                    onChange={() => {}}
                />,
                host
            );
        });
        act(() => host.querySelector<HTMLElement>("button")!.click());
        expect(document.querySelectorAll(".nc-wallpaper-tile")).toHaveLength(0);
        expect(
            Array.from(document.querySelectorAll('[role="option"]')).some((o) =>
                o.textContent!.includes("Aucun")
            )
        ).toBe(true);
        act(() => {
            ReactDOM.unmountComponentAtNode(host);
        });
        delete (window as { NeoAndroid?: unknown }).NeoAndroid;
        expect(mockInvoke).not.toHaveBeenCalled();
    });
});
