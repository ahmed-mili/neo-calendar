import { applyLanguage } from "../i18n";
import { calendarDeletionMessage } from "./calendarDeletionMessage";

describe("calendarDeletionMessage", () => {
    afterEach(() => applyLanguage("fr"));

    it("says how many events go with the calendar", () => {
        applyLanguage("fr");
        expect(calendarDeletionMessage("One Piece", 12)).toContain(
            "« One Piece » contient 12 événements."
        );
        applyLanguage("en");
        expect(calendarDeletionMessage("One Piece", 1)).toContain(
            "“One Piece” contains 1 event."
        );
        expect(calendarDeletionMessage("One Piece", 0)).toContain(
            "contains no events"
        );
    });
});
