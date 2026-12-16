/** @jest-environment jsdom */
import * as React from "react";
import * as ReactDOM from "react-dom";
import { act } from "react-dom/test-utils";
import { SettingsDialog } from "./SettingsPrimitives";
import { applyLanguage } from "../../../src/ui/i18n";

describe("SettingsDialog : retour et croix optionnels", () => {
    let host: HTMLDivElement;
    beforeEach(() => {
        applyLanguage("fr");
        host = document.createElement("div");
        document.body.appendChild(host);
    });
    afterEach(() => {
        act(() => {
            ReactDOM.unmountComponentAtNode(host);
        });
        host.remove();
    });
    const render = (
        props: Partial<React.ComponentProps<typeof SettingsDialog>>
    ) =>
        act(() => {
            ReactDOM.render(
                <SettingsDialog title="Titre" onClose={() => {}} {...props}>
                    <p>corps</p>
                </SettingsDialog>,
                host
            );
        });
    const escape = () =>
        act(() => {
            window.dispatchEvent(
                new KeyboardEvent("keydown", { key: "Escape", bubbles: true })
            );
        });

    it("n'ajoute ni flèche ni croix par défaut, et Échap ferme", () => {
        const onClose = jest.fn();
        render({ onClose });
        expect(document.querySelector(".nc-choice-dialog__back")).toBeNull();
        expect(document.querySelector(".nc-choice-dialog__close")).toBeNull();
        escape();
        expect(onClose).toHaveBeenCalledTimes(1);
    });

    it("avec onBack : flèche, Échap revient en arrière sans fermer", () => {
        const onClose = jest.fn();
        const onBack = jest.fn();
        render({ onClose, onBack, showClose: true });
        const back = document.querySelector<HTMLElement>(
            ".nc-choice-dialog__back"
        )!;
        const close = document.querySelector<HTMLElement>(
            ".nc-choice-dialog__close"
        )!;
        expect(back.getAttribute("aria-label")).toBe("Retour");
        expect(close.getAttribute("aria-label")).toBe("Fermer");
        escape();
        expect(onBack).toHaveBeenCalledTimes(1);
        expect(onClose).not.toHaveBeenCalled();
        act(() => back.click());
        expect(onBack).toHaveBeenCalledTimes(2);
        act(() => close.click());
        expect(onClose).toHaveBeenCalledTimes(1);
    });
});
