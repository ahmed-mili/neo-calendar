import { t } from "../i18n";

/** What removing a calendar takes along, said before it is confirmed. */
export function calendarDeletionMessage(name: string, count: number): string {
    const message =
        count === 0
            ? t(
                  "“{name}” contains no events. Its folder will go to the Recycle Bin."
              )
            : count === 1
            ? t(
                  "“{name}” contains 1 event. Its whole folder will go to the Recycle Bin, and the event will also disappear from your synced devices."
              )
            : t(
                  "“{name}” contains {count} events. Its whole folder will go to the Recycle Bin, and the events will also disappear from your synced devices."
              );
    // The count first: a calendar may be named "{count}", never the reverse.
    // A function, so that a "$&" in the name is not read as a pattern.
    return message
        .replace("{count}", String(count))
        .replace("{name}", () => name);
}
