// Each day of a year, the hours of the week, and the most there has been. All
// three come from one call, /stats/habits, and stand on Charts.

import { addDays, choices, clock, count, dayLong, dayShort, daysBetween, h, length, minutes, monthName, monthShort, num, span, store } from "./kit.js";
import { inJapanese, pager } from "./parts.js";
import { chart } from "./chart.js";
import { inWords, say, shadeIn, shades, squares, weeksOf } from "./squares.js";

const WEEKDAYS = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

/* ---------- Each day of a year ---------- */

/** What the days can show: its name, how much in words, what the shades are
 * written like, and what a day is called that had some of it. */
const COUNTED = {
  time: { name: "Time", key: "seconds", some: length, step: (n) => minutes(n / 60), none: "a day off", days: "with Japanese" },
  characters: { name: "Characters", key: "characters", some: (n) => count(n, "character", "characters"), step: num, none: "no characters", days: "with characters read" },
  cards: { name: "Cards", key: "cards", some: (n) => count(n, "card", "cards"), step: num, none: "no cards", days: "with cards reviewed" },
};

/** `turn` goes to another year, where the page doesn't do that itself. */
export function yearOfDays({ year, first_year, last_year, steps, days }, { counting, choose, turn, leads }) {
  const there = Object.keys(COUNTED).filter((name) => steps[COUNTED[name].key]);
  if (!there.length || !days.length) return null;
  const chosen = there.includes(counting) ? counting : there[0];
  const { name, key, some, step, none, days: called } = COUNTED[chosen];
  const today = store.today.day;
  const of = (day) => day[key];
  const reached = (day) => day.at_goal.includes(key);
  const says = (day) => `${dayLong(day.day)}: ${of(day) ? some(of(day)) : day.day === today ? "nothing yet" : none}${reached(day) ? ", goal reached" : ""}`;
  const [had, goals] = [days.filter(of).length, days.filter(reached).length];
  const ahead = daysBetween(days.at(-1).day, `${year}-12-31`);

  /** The whole year in one, or a half below the other where it is narrow. */
  function blocks() {
    const block = (from, to, ahead) => weeksOf(days, { from, to, ahead, dayOf: (day) => day.day, monthOf: monthShort });
    const summer = days.findIndex((day) => day.day.endsWith("-07-01"));
    if (!matchMedia("(max-width: 699px)").matches) return [block(0, days.length, ahead)];
    if (summer < 0) return [block(0, days.length, daysBetween(days.at(-1).day, `${year}-06-30`))];
    // Nothing is in the half before the log began.
    const began = store.today.first_day >= `${year}-07-01`;
    return [!began && block(0, summer, 0), block(summer, days.length, ahead)].filter(Boolean);
  }
  const picture = () => {
    const drawn = blocks();
    const rows = days.slice(drawn[0].from);
    const skipped = drawn[0].from;
    return squares({
      id: "year-days", name: `${name} on each day of ${year}`, rows, key: (day) => day.day,
      blocks: drawn.map((block) => ({ ...block, from: block.from - skipped, to: block.to - skipped })),
      help: "Each square is a day, and a stronger colour is more. Point at a day, tap it, or use the arrow keys, to read it. Press it, or press Enter, to open it in History.",
      shade: (day) => shadeIn(steps[key])(of(day)), dotted: reached, says,
      start: Math.max(rows.findLastIndex(of), 0),
      unit: ["Day", "Previous day", "Next day"], ids: { before: "year-day-before", after: "year-day-after", open: "open-year-day" },
      link: (day) => [`/history?day=${day.day}`, `Open Day: ${dayLong(day.day)}`], opens: "Open Day", press: true,
      legend: shades(inWords(steps[key], step), goals > 0 && "goal reached", drawn.at(-1).ahead > 0 && "still to come"),
    });
  };
  const to = (by) => async () => {
    await turn(by);
    say(document.querySelector("#year h2")?.textContent ?? "");
  };
  return chart({
    id: "year",
    title: `Every Day of ${year}`,
    sub: `${count(had, "day", "days")} ${called}${goals ? `, ${num(goals)} at goal` : ""}.`,
    rows: days,
    value: of,
    control: [there.length > 1 && choices("count", "What the days show", there.map((name) => [name, COUNTED[name].name]), chosen, choose),
      turn && first_year < last_year && pager("Year", ["Earlier year", to(-1), { id: "year-before", "data-turns": true, "data-to": leads(-1), disabled: year <= first_year }], ["Later year", to(1), { id: "year-after", "data-turns": true, "data-to": leads(1), disabled: year >= last_year }])],
    picture,
    columns: [
      ["Day", (day) => dayLong(day.day)],
      ...there.map((name) => [COUNTED[name].name, ({ [COUNTED[name].key]: value }) => (!value ? "–" : name === "time" ? length(value) : num(value))]),
      ...(goals ? [["Goal Reached", (day) => (reached(day) ? "Yes" : "–")]] : []),
    ],
    empty: `None in ${year}.`,
  });
}

/* ---------- The hours of the week ---------- */

const two = (hour) => `${String(hour % 24).padStart(2, "0")}:00`;

export function hoursOfWeek({ hours, weekdays, steps }) {
  const start = hours[0].hour;
  const rows = WEEKDAYS.flatMap((name, w) => hours.map(({ hour, seconds, days }) => ({ name, w, hour, seconds: seconds[w], days: days[w], of: weekdays[w], average: weekdays[w] ? seconds[w] / weekdays[w] : 0 })));
  const all = rows.reduce((sum, row) => sum + row.seconds, 0);
  const inAll = hours.map(({ hour, seconds }) => ({ hour, seconds: seconds.reduce((sum, n) => sum + n, 0) }));
  const most = inAll.reduce((best, hour) => (hour.seconds > best.seconds ? hour : best));
  const between = (hour) => `${two(hour)}\u00a0–\u00a0${two(hour + 1)}`;
  // 01:00 is in the night after the evening it is counted with.
  const when = ({ name, w, hour }) => `${hour < start ? `Night to ${WEEKDAYS[(w + 1) % 7]}` : name}, ${between(hour)}`;
  const average = (seconds) => (seconds ? length(Math.max(seconds, 1)) : "–");
  return chart({
    id: "hours",
    title: "Time by Weekday and Hour",
    sub: `${two(most.hour)} to ${two(most.hour + 1)} has the most, ${Math.round((most.seconds / all) * 100)}% of the time.${start ? " Hours after midnight are with the evening before." : ""}`,
    rows: hours,
    inOrder: true,
    value: ({ seconds }) => seconds.reduce((sum, n) => sum + n, 0),
    picture: () => squares({
      id: "week-hours", name: "Time in each hour of the week", rows, key: (row) => `${row.w}-${row.hour}`, across: true, lines: WEEKDAYS.map((name) => name.slice(0, 3)),
      blocks: [{ from: 0, to: rows.length, names: hours.flatMap(({ hour }, i) => (i % 4 ? [] : [[i, two(hour)]])) }],
      help: "Each square is an hour on a day of the week, and a stronger colour is more time. Point at one, tap it, or use the arrow keys, to read it.",
      shade: (row) => shadeIn(steps)(row.average),
      says: (row) => `${when(row)}: ${row.seconds ? `${average(row.average)} on average, on ${num(row.days)} of ${num(row.of)} ${row.name}s` : "nothing"}`,
      start: rows.reduce((best, row, i) => (row.average > rows[best].average ? i : best), 0),
      unit: ["Hour", "Previous hour", "Next hour"], ids: { before: "hour-before", after: "hour-after" },
      legend: shades(inWords(steps, (seconds) => minutes(seconds / 60))),
    }),
    columns: [["Hour", ({ hour }) => between(hour)], ...WEEKDAYS.map((name, w) => [name.slice(0, 3), ({ seconds }) => (weekdays[w] ? average(seconds[w] / weekdays[w]) : "–")])],
    empty: "",
  });
}

/* ---------- The most there has been ---------- */

/** `of` is the year, or nothing for all of the time. */
export function bestOf({ session, time, characters, cards, week, month }, of) {
  const day = (day) => `/history?day=${day}`;
  const rows = [
    session && ["Longest session", length(session.counted), [dayShort(session.day), `, ${clock(session.start)}, `, h("span", inJapanese(session.title), session.title || session.activity)], day(session.day)],
    time && ["Most time in a day", length(time.seconds), dayShort(time.day), day(time.day)],
    characters && ["Most characters in a day", num(characters.characters), dayShort(characters.day), day(characters.day)],
    cards && ["Most cards in a day", num(cards.cards), dayShort(cards.day), day(cards.day)],
    week && ["Best week", length(week.seconds), span(week.from, week.to), `/charts?range=week&day=${week.from}`],
    month && ["Best month", length(month.seconds), monthName(month.from), `/charts?range=month&day=${month.from}`],
  ].filter(Boolean);
  if (!rows.length) return null;
  return h("section", { class: "panel", id: "bests" }, h("h2", {}, of ? `Bests of ${of}` : "Bests of All Time"),
    h("ul", { class: "bests" }, rows.map(([name, value, when, href]) => h("li", {}, h("a", { href }, h("span", {}, h("span", {}, name), h("span", { class: "sub" }, when)), " ", h("b", {}, value))))));
}
