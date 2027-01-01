import {
    dayKey,
    nextPrayer,
    prayerLinesFor,
    prayersOn,
    withJumua,
    type PrayerTimetable,
} from "./prayerTimes";
import {
    jumuaChoices,
    parsePrayerTimetables,
    prayerTimetableById,
} from "./prayerTimetables";

/** Une table minuscule, aux heures rondes, pour que les attentes se lisent. */
const table: PrayerTimetable = {
    id: "essai",
    name: "Mosquée d'essai",
    year: 2026,
    jumua: ["13:00", "14:00"],
    days: {
        // [fajr, chourouk, dhuhr, asr, maghrib, isha]
        "09-01": [6 * 60, 8 * 60, 13 * 60 + 30, 17 * 60, 20 * 60, 21 * 60 + 30],
        "09-04": [6 * 60, 8 * 60, 13 * 60 + 30, 17 * 60, 20 * 60, 21 * 60 + 30],
        "09-05": [6 * 60, 8 * 60, 13 * 60 + 30, 17 * 60, 20 * 60, 21 * 60 + 30],
    },
};

const at = (iso: string) => new Date(iso);

describe("the prayers of a day", () => {
    it("gives five, without sunrise among them", () => {
        const prayers = prayersOn(table, at("2026-09-01T10:00:00"));
        expect(prayers.map((prayer) => prayer.name)).toEqual([
            "fajr",
            "dhuhr",
            "asr",
            "maghrib",
            "isha",
        ]);
        // Chourouk est le lever du soleil, la fin du temps de Fajr : lu dans le
        // PDF, jamais affiché comme une prière.
        expect(prayers.some((prayer) => prayer.minutes === 8 * 60)).toBe(false);
    });

    /*
     * Le vendredi, la prière de midi est la prière commune : Dhuhr n'a pas lieu
     * en plus, il est remplacé. Une mosquée qui annonce deux séances en a bien
     * deux — deux prêches faute de place — donc les deux sont rendues.
     */
    it("replaces Dhuhr by the Jumu'a sessions on a Friday", () => {
        const friday = prayersOn(table, at("2026-09-04T10:00:00"));
        expect(friday.map((prayer) => prayer.name)).toEqual([
            "fajr",
            "jumua",
            "jumua",
            "asr",
            "maghrib",
            "isha",
        ]);
        expect(
            friday
                .filter((prayer) => prayer.name === "jumua")
                .map((prayer) => prayer.minutes)
        ).toEqual([13 * 60, 14 * 60]);
        expect(friday.some((prayer) => prayer.name === "dhuhr")).toBe(false);
    });

    it("says nothing for a day the timetable does not cover", () => {
        expect(prayersOn(table, at("2026-09-02T10:00:00"))).toEqual([]);
        // L'année suivante n'est pas dans la table : rien, plutôt qu'une heure
        // reprise à l'aveugle sur le même jour de l'année précédente.
        expect(prayersOn(table, at("2027-09-01T10:00:00"))).toEqual([]);
    });
});

describe("the next prayer", () => {
    it("is the first one still to come today", () => {
        expect(nextPrayer(table, at("2026-09-01T10:00:00"))).toMatchObject({
            name: "dhuhr",
            minutes: 13 * 60 + 30,
        });
        expect(nextPrayer(table, at("2026-09-01T19:59:00"))).toMatchObject({
            name: "maghrib",
        });
    });

    it("is exclusive: a prayer happening this very minute is not to come", () => {
        expect(nextPrayer(table, at("2026-09-01T13:30:00"))).toMatchObject({
            name: "asr",
        });
    });

    // Passé Isha il n'y a plus rien à attendre du jour, et le trait doit
    // pouvoir désigner une autre colonne que celle d'aujourd'hui.
    it("crosses midnight to tomorrow's Fajr after Isha", () => {
        const next = nextPrayer(table, at("2026-09-04T23:00:00"));
        expect(next).toMatchObject({ name: "fajr", minutes: 6 * 60 });
        expect(next?.date.getDate()).toBe(5);
    });

    it("is nothing at all when tomorrow is not covered either", () => {
        expect(nextPrayer(table, at("2026-09-05T23:00:00"))).toBeNull();
    });

    it("takes the second Jumu'a session as next once the first has passed", () => {
        expect(nextPrayer(table, at("2026-09-04T13:15:00"))).toMatchObject({
            name: "jumua",
            minutes: 14 * 60,
        });
    });
});

describe("the timetables read from the data folder", () => {
    it("keeps the readable ones and drops a damaged one", () => {
        const damaged = [
            { ...table, year: "2026" },
            { ...table, jumua: ["13h"] },
            { ...table, days: { "09-01": [360, 480] } },
            { id: "sans-rien" },
            null,
        ];
        expect(parsePrayerTimetables([damaged[0], table, ...damaged])).toEqual([
            table,
        ]);
    });

    it("is no mosque at all without the file", () => {
        expect(parsePrayerTimetables([])).toEqual([]);
        expect(parsePrayerTimetables(undefined)).toEqual([]);
        expect(parsePrayerTimetables({ id: "essai" })).toEqual([]);
    });

    it("is found by id, and nothing is found without one", () => {
        expect(prayerTimetableById([table], "essai")).toBe(table);
        expect(prayerTimetableById([table], null)).toBeNull();
        expect(prayerTimetableById([table], "mosquée inconnue")).toBeNull();
    });

    it("puts the day keys in the shape dayKey builds", () => {
        expect(table.days[dayKey(new Date(2026, 8, 1))]).toBeDefined();
    });
});

describe("the lines the grid is asked to draw", () => {
    /*
     * Ce que le téléphone montre, et ce que l'ordinateur montre au repos : la
     * prochaine prière, une seule.
     */
    it("is the next prayer alone when nothing is held", () => {
        expect(
            prayerLinesFor({
                timetable: table,
                now: at("2026-09-01T10:00:00"),
                showAll: false,
            })
        ).toEqual([
            {
                date: new Date(2026, 8, 1),
                hours: 13.5,
                minutes: 13 * 60 + 30,
                next: true,
                name: "dhuhr",
            },
        ]);
    });

    // Tant qu'on tient la touche : les cinq heures du jour, et la prochaine
    // reste la seule marquée comme telle — deux traits à la même hauteur se
    // disputeraient la même rangée.
    it("adds the rest of the day while the key is held, without doubling the next", () => {
        const lines = prayerLinesFor({
            timetable: table,
            now: at("2026-09-01T10:00:00"),
            showAll: true,
        });
        expect(lines).toHaveLength(5);
        expect(lines.filter((line) => line.next)).toHaveLength(1);
        expect(lines.map((line) => line.hours).sort((a, b) => a - b)).toEqual([
            6, 13.5, 17, 20, 21.5,
        ]);
    });

    it("draws six on a Friday, the two Jumu'a sessions counted", () => {
        const lines = prayerLinesFor({
            timetable: table,
            now: at("2026-09-04T10:00:00"),
            showAll: true,
        });
        expect(lines).toHaveLength(6);
        expect(
            lines.filter((line) => line.hours === 13 || line.hours === 14)
        ).toHaveLength(2);
    });

    // Le trait de la prochaine prière peut désigner demain : passé Isha, c'est
    // le Fajr du lendemain, donc une autre colonne.
    it("puts the next line on tomorrow's column after Isha", () => {
        const [line] = prayerLinesFor({
            timetable: table,
            now: at("2026-09-04T23:00:00"),
            showAll: false,
        });
        expect(line.date.getDate()).toBe(5);
        expect(line.hours).toBe(6);
    });

    it("draws nothing at all without a mosque", () => {
        expect(
            prayerLinesFor({
                timetable: null,
                now: at("2026-09-01T10:00:00"),
                showAll: true,
            })
        ).toEqual([]);
    });
});

/*
 * Tenir P montre la journée qu'on regarde, et rien d'autre.
 *
 * Passé Isha, la prochaine prière est le Fajr du lendemain. Au repos c'est
 * exactement ce qu'il faut désigner, fût-ce dans la colonne d'à côté ; mais
 * pendant que la touche est tenue, ce trait-là tombait à quelques minutes de
 * ceux d'aujourd'hui, une colonne plus loin, et les deux se lisaient comme une
 * seule barre brisée en deux.
 */
describe("the hours P puts on the grid", () => {
    const eveningOfTheFourth = at("2026-09-04T22:00:00");

    it("keeps only the day being read while the key is held", () => {
        const lines = prayerLinesFor({
            timetable: table,
            now: eveningOfTheFourth,
            showAll: true,
        });

        expect(lines).not.toHaveLength(0);
        const theFourth = new Date(2026, 8, 4).getTime();
        expect(lines.every((line) => line.date.getTime() === theFourth)).toBe(
            true
        );
    });

    it("still points at tomorrow's Fajr when nothing is held", () => {
        const lines = prayerLinesFor({
            timetable: table,
            now: eveningOfTheFourth,
            showAll: false,
        });

        expect(lines).toHaveLength(1);
        expect(lines[0].date.getTime()).toBe(new Date(2026, 8, 5).getTime());
    });

    // Le trait dit à quelle hauteur, pas à quelle minute : sans le chiffre
    // dans la gouttière, l'heure exacte d'une prière ne se lit nulle part.
    it("carries the minute of each hour, so the gutter can print it", () => {
        const lines = prayerLinesFor({
            timetable: table,
            now: at("2026-09-01T10:00:00"),
            showAll: true,
        });

        expect(lines.map((line) => line.minutes).sort((a, b) => a - b)).toEqual(
            [6 * 60, 13 * 60 + 30, 17 * 60, 20 * 60, 21 * 60 + 30]
        );
    });
});

/*
 * La Jumu'a peut se faire ailleurs que là où l'on suit les horaires : la
 * table garde ses cinq heures, seules les séances du vendredi changent.
 */
describe("a timetable with other Jumu'a sessions", () => {
    it("keeps everything but the Friday sittings", () => {
        const other = withJumua(table, ["13:30"]);
        expect(other.jumua).toEqual(["13:30"]);
        expect(other.name).toBe(table.name);
        expect(
            prayersOn(other, at("2026-09-04T10:00:00")).map((p) => p.minutes)
        ).toEqual([6 * 60, 13 * 60 + 30, 17 * 60, 20 * 60, 21 * 60 + 30]);
    });

    it("is the very same table when nothing changes", () => {
        // La même référence, pour que rien en aval ne croie à un changement.
        expect(withJumua(table, undefined)).toBe(table);
        expect(withJumua(table, ["13:00", "14:00"])).toBe(table);
    });

    it("names the Jumu'a line so the grid can draw it apart", () => {
        const lines = prayerLinesFor({
            timetable: table,
            now: at("2026-09-04T12:00:00"),
            showAll: true,
        });
        expect(lines.map((line) => line.name)).toEqual([
            "fajr",
            "jumua",
            "jumua",
            "asr",
            "maghrib",
            "isha",
        ]);
    });
});

/*
 * Les séances de Jumu'a qu'on peut choisir : celles des mosquées enregistrées,
 * et rien d'autre. Une heure que deux mosquées partagent n'est proposée
 * qu'une fois, avec les deux noms.
 */
describe("the Jumu'a sittings one can choose from", () => {
    it("lists each clock time once, in order, with the mosques that hold it", () => {
        const other = { ...table, id: "autre", name: "Autre mosquée" };
        const choices = jumuaChoices([
            { ...table, jumua: ["14:00", "13:00"] },
            { ...other, jumua: ["12:30", "13:00"] },
        ]);
        expect(choices).toEqual([
            { time: "12:30", mosques: ["Autre mosquée"] },
            { time: "13:00", mosques: ["Mosquée d'essai", "Autre mosquée"] },
            { time: "14:00", mosques: ["Mosquée d'essai"] },
        ]);
    });
});
