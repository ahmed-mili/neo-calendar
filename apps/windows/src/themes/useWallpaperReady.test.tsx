/** @jest-environment jsdom */
import * as React from "react";
import * as ReactDOM from "react-dom";
import { act } from "react-dom/test-utils";
import { useWallpaperReady } from "./useWallpaperReady";
import { folderImageUrl } from "./wallpaperFolder";

jest.mock("@tauri-apps/api/core", () => ({ invoke: jest.fn() }), {
    virtual: true,
});

let images: Array<{ src: string; onload?: () => void; onerror?: () => void }>;
const RealImage = window.Image;

function Probe({ url }: { url: string | null }) {
    return <i data-ready={String(useWallpaperReady(url))} />;
}

describe("useWallpaperReady pour un fond personnel", () => {
    let host: HTMLDivElement;
    beforeEach(() => {
        images = [];
        (window as unknown as { Image: unknown }).Image = function () {
            const image = { src: "" } as (typeof images)[number];
            images.push(image);
            return image;
        };
        host = document.createElement("div");
        document.body.appendChild(host);
    });
    afterEach(() => {
        act(() => {
            ReactDOM.unmountComponentAtNode(host);
        });
        host.remove();
        window.Image = RealImage;
    });
    const ready = () => host.querySelector("i")!.getAttribute("data-ready");
    const render = (url: string | null) =>
        act(() => {
            ReactDOM.render(<Probe url={url} />, host);
        });

    it("est vrai d'emblée, faux si l'image échoue, et réessaie au focus", () => {
        render(folderImageUrl("a b.jpg"));
        expect(ready()).toBe("true");
        act(() => images[0].onerror!());
        expect(ready()).toBe("false");
        act(() => {
            window.dispatchEvent(new Event("focus"));
        });
        const retry = images[images.length - 1];
        act(() => retry.onload!());
        expect(ready()).toBe("true");
    });

    it("ne sonde rien pour un fond du catalogue", () => {
        render("/themes/neo-wallpapers/x.jpg");
        expect(images).toHaveLength(0);
        expect(ready()).toBe("true");
    });
});
