/** @jest-environment jsdom */
import React, { useState } from "react";
import ReactDOM from "react-dom";
import { act } from "react-dom/test-utils";
import ConfirmDialog from "./ConfirmDialog";

/** A parent that re-renders on failure, with a new onClose every time. */
function Host() {
    const [, setFailure] = useState("");
    return (
        <ConfirmDialog
            open
            title="Delete"
            message="Sure?"
            onClose={() => {}}
            onConfirm={async () => {
                await Promise.resolve();
                setFailure("refused");
                throw new Error("The folder could not be removed.");
            }}
        />
    );
}

describe("ConfirmDialog", () => {
    let host: HTMLElement;
    beforeEach(() => {
        host = document.body.appendChild(document.createElement("div"));
    });
    afterEach(() => {
        ReactDOM.unmountComponentAtNode(host);
        host.remove();
    });

    it("keeps the error on screen when its parent re-renders", async () => {
        act(() => {
            ReactDOM.render(<Host />, host);
        });
        const buttons = document.querySelectorAll<HTMLButtonElement>(
            ".nc-confirm-dialog footer button"
        );
        await act(async () => {
            buttons[1].click();
            await new Promise((resolve) => setTimeout(resolve, 20));
        });
        expect(
            document.querySelector(".nc-confirm-dialog__error")?.textContent
        ).toBe("The folder could not be removed.");
    });
});
