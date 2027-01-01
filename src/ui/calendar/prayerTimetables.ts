/**
 * Les mosquées dont l'application connaît le calendrier.
 *
 * Aucune n'est livrée avec l'app : les mosquées qu'on suit disent où l'on vit.
 * Elles se lisent dans `.neo-calendar/prayer-timetables.json`, dans le dossier
 * de notes, que `scripts/import-prayer-calendar.mjs` remplit à partir du PDF de
 * la mosquée. L'ordre du fichier est celui des réglages.
 */
import type { PrayerTimetable } from "./prayerTimes";

const isMinutes = (value: unknown): value is number[] =>
    Array.isArray(value) &&
    value.length === 6 &&
    value.every((minute) => Number.isInteger(minute));

const isTimetable = (value: unknown): value is PrayerTimetable => {
    const table = value as Partial<PrayerTimetable> | null;
    return (
        typeof table?.id === "string" &&
        typeof table.name === "string" &&
        Number.isInteger(table.year) &&
        Array.isArray(table.jumua) &&
        table.jumua.every((time) => /^\d{2}:\d{2}$/.test(String(time))) &&
        typeof table.days === "object" &&
        table.days !== null &&
        Object.values(table.days).every(isMinutes)
    );
};

/** Ce que le fichier contient de lisible. Une table abîmée est laissée de côté :
 *  mieux vaut une mosquée en moins qu'une heure inventée. */
export function parsePrayerTimetables(value: unknown): PrayerTimetable[] {
    return Array.isArray(value) ? value.filter(isTimetable) : [];
}

export function prayerTimetableById(
    timetables: readonly PrayerTimetable[],
    id: string | null | undefined
): PrayerTimetable | null {
    if (!id) return null;
    return timetables.find((timetable) => timetable.id === id) ?? null;
}

/** Une séance de Jumu'a qu'on peut choisir, et les mosquées qui la tiennent. */
export interface JumuaChoice {
    /** « HH:MM ». */
    time: string;
    mosques: string[];
}

/**
 * Les séances de Jumu'a parmi lesquelles choisir : celles des mosquées
 * enregistrées, et rien d'autre. Une heure que deux mosquées partagent n'est
 * proposée qu'une fois, avec les deux noms.
 */
export function jumuaChoices(
    timetables: readonly PrayerTimetable[]
): JumuaChoice[] {
    const byTime = new Map<string, string[]>();
    for (const timetable of timetables) {
        for (const time of timetable.jumua) {
            byTime.set(time, [...(byTime.get(time) ?? []), timetable.name]);
        }
    }
    return [...byTime.entries()]
        .sort(([left], [right]) => left.localeCompare(right))
        .map(([time, mosques]) => ({ time, mosques }));
}
