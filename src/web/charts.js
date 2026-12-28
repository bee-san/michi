// Charts: time, characters, cards and known cards, over a day or over years.
// The time is shown by title, with its cover, or by activity. What is only about
// Anki is a view of its own (anki.js), and so are the words (words.js) and the
// kanji (kanji.js).

import { addDays, addMonths, button, choices, clock, compact, count, dayLong, dayNumber, dayShort, daysBetween, get, h, iconButton, later, length, minutes, monday, monthEnd, monthName, monthShort, monthStart, num, partsOf, signed, span, store, weekday } from "./kit.js";
import { atGoal, bar, covers, goalDays, hugeTime, inJapanese, mid, sign, slotOf, swatch, thumb } from "./parts.js";
import { chart, zoomHelp } from "./chart.js";
import { speedCards } from "./speed.js";
import { bestOf, hoursOfWeek, yearOfDays } from "./habits.js";

const VIEWS = [["study", "Overview"], ["anki", "Anki"], ["words", "Words"], ["kanji", "Kanji"]];
const RANGES = [["day", "Day"], ["week", "Week"], ["month", "Month"], ["year", "Year"], ["all", "All"]];

/** The first and last day of the period a day is in. */
function period(range, day) {
  switch (range) {
    case "day": return [day, day];
    case "week": return [monday(day), addDays(monday(day), 6)];
    case "month": return [monthStart(day), monthEnd(day)];
    case "year": return [`${day.slice(0, 4)}-01-01`, `${day.slice(0, 4)}-12-31`];
    default: return [null, store.today.day];
  }
}

/** The same day one period on, or the last one there is. */
function shift(range, day, by) {
  const to = range === "day" ? addDays(day, by) : range === "week" ? addDays(day, by * 7) : addMonths(day, range === "year" ? by * 12 : by);
  return to > store.today.day ? store.today.day : to;
}

const periodName = (range, from, to) =>
  ({ day: () => dayLong(from), month: () => monthName(from), year: () => from.slice(0, 4), all: () => "All Time" }[range] ?? (() => span(from, to)))();

/** One bar for each day, week or month, so that there are never too many. */
export const unitFor = (days) => (days <= 93 ? "day" : days <= 800 ? "week" : "month");

const HOUR = 3600;
export const TIME_STEPS = [60, 300, 600, 900, 1800, HOUR, 2 * HOUR, 3 * HOUR, 5 * HOUR, 10 * HOUR, 20 * HOUR, 50 * HOUR, 100 * HOUR];
/** Short, since a phone has little room there: 45 m, 1 h, 1.5 h, 75 m. */
export const timeAxis = (seconds) => (!seconds ? "0" : seconds % HOUR === 0 || (seconds > HOUR && seconds % 1800 === 0) ? `${num(seconds / HOUR)} h` : `${num(seconds / 60)} m`);

export const NOT_YET = [["", "still to come"]];

/* ---------- What the time went into ---------- */

/** So many titles have a colour of their own: more can't be told apart in a bar. */
const COLOURED = 5;
/** And so many are listed. */
const LISTED = 12;
/** The colour of everything that has none. */
const REST = 7;

/** The parts of the time: by title if they want that and there are some, else by
 * activity. Each is `{ name, slot, of(row), lead, seconds, href, lang }`. */
function partsBy(rows, titles, more) {
  const total = (of) => rows.reduce((sum, row) => sum + of(row), 0);
  if (!titles) {
    const used = store.activities.filter((activity) => rows.some((row) => row.activities.some((part) => part.id === activity.id)));
    return used.map((activity) => {
      const of = (row) => row.activities.find((part) => part.id === activity.id)?.seconds ?? 0;
      return { name: activity.name, slot: slotOf(activity), of, seconds: total(of), lead: () => sign(activity) };
    });
  }
  const own = titles.slice(0, COLOURED).map((title, i) => ({
    name: title.title, slot: i, of: (row) => row.titles[i], seconds: title.seconds, lead: () => thumb(title), href: `/shelf?title=${title.id}`, ...inJapanese(title.title),
  }));
  const rest = (row) => row.seconds - own.reduce((sum, part) => sum + part.of(row), 0);
  const left = total(rest);
  const sub = more > 0 ? `${count(more, "more title", "more titles")}, and time without one` : "Time without a title, such as Anki";
  return left > 0 ? [...own, { name: "Everything Else", slot: REST, of: rest, seconds: left, sub }] : own;
}

/** The meaning of the colours and how much each part had, in one. */
function breakdown(parts) {
  // One alone has all of the number above.
  if (parts.length === 1 && !parts[0].href) return h("p", { class: "only" }, swatch(parts[0].slot), parts[0].lead?.(), h("span", {}, "All of it ", h("b", {}, parts[0].name)));
  const most = Math.max(...parts.map((part) => part.seconds), 1);
  const row = ({ name, slot, seconds, lead, href, lang, sub }) => {
    const inside = [slot === undefined ? h("i", {}) : swatch(slot), lead?.() ?? h("i", {}), h("span", { class: "what" }, h("b", { lang }, name), sub && h("span", { class: "sub" }, sub), bar(seconds / most, `${name}: ${length(seconds)}`, slot === undefined ? "" : `c${slot}`)), h("span", { class: "len" }, length(seconds))];
    return h("li", {}, href ? h("a", { class: "share", href }, inside) : h("div", { class: "share" }, inside));
  };
  return h("ul", { class: `shares ${parts.length === 1 ? "alone" : ""}` }, parts.map(row));
}

/** The time in columns, whether its rows are hours or months. */
function timeChart(rows, { parts, column, ...rest }) {
  return chart({
    id: "time",
    rows,
    value: (row) => (row.future ? null : row.seconds),
    parts: (row) => parts.map((part) => [part.slot, part.of(row)]),
    sizes: TIME_STEPS,
    axis: timeAxis,
    tell: (row) => row.future ? NOT_YET : [
      ["", row.seconds ? length(row.seconds) : "nothing"],
      ...parts.filter((part) => part.of(row) > 0).map((part) => [part.name, length(part.of(row)), part.slot]),
      ...(row.by === "day" && atGoal(row) ? [["", "Day at goal"]] : []),
    ],
    columns: [
      [column, (row) => row.name],
      ...parts.map((part) => [part.href ? h("span", { class: "of", lang: part.lang }, part.lead(), part.name) : part.name, (row) => (part.of(row) ? length(part.of(row)) : "–")]),
      ["Total", (row) => h("b", {}, length(row.seconds))],
    ],
    below: breakdown(parts),
    height: 260,
    empty: "No time in this period. Choose another one, or add time.",
    ...rest,
  });
}

/* ---------- A single day ---------- */

/** Its hours, and the other numbers next to the day before. */
async function oneDay(day) {
  const [answer, { rows: [before, now] }, { titles }] = await Promise.all([get(`/days/${day}`), get(`/stats/series?by=day&from=${addDays(day, -1)}&to=${day}`), get(`/stats/series?by=day&from=${day}&to=${day}&titles=${LISTED}`)]);
  const start = answer.hours[0] ? Number(clock(answer.hours[0].start).slice(0, 2)) - answer.hours[0].hour : 4;
  // Counted back from the end of the day, as its start isn't in the answer.
  const passed = day === store.today.day ? 24 - Math.floor((Date.parse(store.today.ends_at) - Date.parse(store.today.now)) / 3600000) : 25;
  const rows = Array.from({ length: Math.max(24, (answer.hours.at(-1)?.hour ?? 0) + 1) }, (_, hour) => {
    const at = `${String((start + hour + 24) % 24).padStart(2, "0")}:00`;
    const found = answer.hours.find((row) => row.hour === hour);
    return { name: found ? clock(found.start) : at, tick: at, place: hour, future: hour >= passed, seconds: found?.seconds ?? 0, activities: found?.activities ?? [] };
  });
  const figure = (title, value, what, earlier, more) =>
    h("section", { class: "panel" }, h("h2", {}, title), value === null ? h("p", { class: "empty" }, "No reviews yet") : mid([[value]], h("span", {}, what)),
      earlier !== null && h("p", { class: "sub" }, `The day before: ${num(earlier)}`), more);
  return [
    whole(answer.seconds, [answer.goal?.reached ? `The goal of ${minutes(answer.goal.target)} was reached.` : null]),
    timeChart(rows, { parts: partsBy(rows), title: "Time per Hour", column: "Hour", steps: [1, 2, 3, 4, 6, 8] }),
    titles.length > 0 && h("section", { class: "panel" }, h("h2", {}, "What It Went Into"), covers(titles)),
    h("div", { class: "three" },
      figure("Characters", answer.characters, "read", before.characters,
        answer.speed.map((kind) => h("p", { class: "sub" }, `${kind.activity}: ${num(kind.speed)} an hour`))),
      figure("Cards", answer.cards, "reviewed in Anki", before.cards),
      figure("Known Cards", now.known_cards, "at the end of the day", before.known_cards)),
  ];
}

/** The number of the page, and what puts it in place. */
const whole = (seconds, words) => h("section", { class: "panel whole", "aria-label": "The time in all" }, hugeTime(seconds, `${length(seconds)} in all`),
  h("p", { class: "say" }, words.filter(Boolean).join(" ")));

/* ---------- Several days ---------- */

/** `days` is how many the chart covers. Over more than a year, labels need one. */
export function named(row, by, days) {
  const { from, to } = row;
  const name = by === "month" ? monthName(from) : span(from, to);
  if (by === "day") return { name, tick: days <= 7 ? weekday(from) : `${dayNumber(from)} ${monthShort(from)}`, opens: false };
  if (by === "week") return { name, tick: `${days > 366 ? "" : `${dayNumber(from)} `}${monthShort(from)}${days > 366 ? ` ${from.slice(0, 4)}` : ""}`, opens: true };
  return { name, tick: from.slice(5, 7) === "01" ? from.slice(0, 4) : monthShort(from), opens: true };
}

export const PER = { day: "Day", week: "Week", month: "Month" };

/** Rows from the API as a chart needs them. */
export function rowsOf(sent, by, covered) {
  const months = (day) => Number(day.slice(0, 4)) * 12 + Number(day.slice(5, 7)) - 1;
  return sent.map((row, i) => ({ ...row, by, future: row.from > store.today.day, ...named(row, by, covered), place: by === "month" ? months(row.from) : i }));
}

/** How many rows apart the labels below a chart can be. */
export const labelSteps = (by, covered) => by === "month" ? [1, 3, 6, 12, 24, 60] : Array.from({ length: 100 }, (_, i) => i + 1)
  // Every month once at most, where the labels are months.
  .filter((step) => by === "day" || covered <= 366 || step >= 5);

/** The year whose days are shown: the one of the page, or over all of the time
 * the one that was turned to. Shorter periods have none. */
function yearShown(range, from, zoomed, asked) {
  const last = Number(store.today.day.slice(0, 4));
  if (zoomed || !["year", "all"].includes(range)) return null;
  if (range === "year") return Number(from.slice(0, 4));
  const first = Number((store.today.first_day ?? store.today.day).slice(0, 4));
  return /^\d{4}$/.test(asked) ? Math.min(Math.max(Number(asked), first), last) : last;
}

async function manyDays(range, from, to, zoom, unzoom, { params, go }) {
  const today = store.today.day;
  const year = yearShown(range, from, unzoom, params.get("year"));
  const sum = await get(`/stats/summary?${unzoom ? `from=${from}&to=${to}` : `range=${range}&anchor=${to < today ? to : today}`}`);
  // For “All”, only the server knows the first day.
  from ??= sum.from;
  const covered = daysBetween(from, to) + 1;
  const by = unitFor(covered);
  const asked = `by=${by}&from=${from}&to=${to}`;
  const [{ rows: sent, titles, titles_in_all }, speed, habits] = await Promise.all([get(`/stats/series?${asked}&titles=${LISTED}`), get(`/stats/speed?${asked}`),
    // Two weeks are the least for a habit, and only a year or more has bests.
    covered >= 14 || year ? get(`/stats/habits?${[range !== "all" || unzoom ? `from=${from}&to=${to}` : "", year ? `year=${year}` : ""].filter(Boolean).join("&")}`) : {}]);
  const rows = rowsOf(sent, by, covered);
  const days = Math.max(sum.days, 1);
  const total = (of) => rows.reduce((sum, row) => sum + of(row), 0);
  const now = (row) => by === "day" && row.from === today;
  const shared = { rows, now, steps: labelSteps(by, covered), column: PER[by], zoom, unzoom };

  const plain = (id, title, key, one, more, empty) => chart({
    ...shared,
    id,
    title: `${title} per ${PER[by]}`,
    figures: [[total((row) => row[key])]],
    words: `${total((row) => row[key]) === 1 ? one : more}, ${num(Math.round(total((row) => row[key]) / days))} a day`,
    value: (row) => (row.future ? null : row[key]),
    axis: compact,
    tell: (row) => row.future ? NOT_YET : [["", count(row[key], one, more)]],
    columns: [[PER[by], (row) => row.name], [title, (row) => num(row[key])]],
    empty,
  });

  const known = rows.filter((row) => row.known_cards !== null);
  const change = known.length ? known.at(-1).known_cards - known[0].known_cards : 0;
  // Titles come first, but not if most of the picture would then be “Everything Else”.
  const coloured = titles.slice(0, COLOURED).reduce((sum, title) => sum + title.seconds, 0);
  const usual = coloured * 2 >= sum.seconds ? "titles" : "activities";
  const byTitle = titles.length > 0 && (["titles", "activities"].includes(params.get("of")) ? params.get("of") : usual) === "titles";
  const parts = partsBy(rows, byTitle ? titles : null, titles_in_all - COLOURED);
  const more = byTitle ? titles.slice(COLOURED) : [];
  const { previous } = sum;
  const going = previous?.seconds_at_same_point !== null;
  const before = previous && (going ? previous.seconds_at_same_point : previous.seconds);
  const at = goalDays(sum.goal_days);
  const week = [habits.when && hoursOfWeek(habits.when), year && bestOf(habits.bests, range === "year" && year)].filter(Boolean);
  return [
    whole(sum.seconds, [
      `${length(sum.average.seconds)} a day${at ? `, and ${at} at goal` : ""}.`,
      before > 0 && `${unzoom ? (previous.from === previous.to ? "The day before" : `The ${count(daysBetween(previous.from, previous.to) + 1, "day", "days")} before`) : `The ${range} before`} had ${length(before)}${going ? " at this point" : ""}.`]),
    timeChart(rows, {
      ...shared,
      parts,
      title: `Time per ${PER[by]}`,
      control: titles.length > 0 && choices("of", "Show the time by", [["titles", "Titles"], ["activities", "Activities"]], byTitle ? "titles" : "activities", (value) => go({ of: value })),
      target: (row) => row.target && row.target * 60,
      below: [breakdown(parts), more.length > 0 && h("details", { id: "more-titles" }, h("summary", {}, `${count(titles_in_all - COLOURED, "More Title", "More Titles")}`),
        breakdown(more.map((title) => ({ name: title.title, seconds: title.seconds, lead: () => thumb(title), href: `/shelf?title=${title.id}`, ...inJapanese(title.title) }))),
        titles_in_all > LISTED && h("p", {}, h("a", { class: "out", href: "/shelf?sort=time" }, "All Titles on the Shelf")))].filter(Boolean),
    }),
    (known.length > 0 || rows.some((row) => row.seconds || row.cards || row.characters)) && zoomHelp(),
    year && yearOfDays(habits.year, { counting: params.get("count"), choose: (count) => go({ count }), turn: range === "all" && ((year) => go({ year: String(year) })) }),
    h("div", { class: "beside" },
      plain("characters", "Characters", "characters", "character", "characters", "No characters in this period."),
      plain("cards", "Cards Reviewed", "cards", "card", "cards", "No cards reviewed in this period. Choose another one, or open Anki.")),
    chart({
      ...shared,
      id: "known",
      line: true,
      title: "Known Cards",
      figures: known.length ? [[known.at(-1).known_cards]] : null,
      words: known.length ? `${known.at(-1).to < today && to < today ? "known at the end" : "now known"}, ${signed(change)} since ${dayShort(known[0].to < today ? known[0].to : today)}` : "",
      value: (row) => row.known_cards,
      event: (row) => row.cards_reset,
      eventName: "Cards reset",
      axis: compact,
      tell: (row) => row.future ? NOT_YET : [["", row.known_cards === null ? "no reviews yet" : count(row.known_cards, "card", "cards")]],
      columns: [
        [PER[by], (row) => row.name],
        ["Known at the End", (row) => num(row.known_cards)],
        ["Change", (row, before) => (before?.known_cards == null ? "–" : signed(row.known_cards - before.known_cards))],
      ],
      empty: "No known cards yet.",
    }),
    week.length > 1 ? h("div", { class: "beside uneven" }, week) : week,
    speedCards(speed, { ...shared, kind: params.get("kind"), choose: (kind) => go({ kind }) }),
  ];
}

export async function view(context) {
  const { params, go } = context;
  const today = store.today.day;
  const valid = (text) => (/^\d{4}-\d\d-\d\d$/.test(text) ? text : null);
  const show = VIEWS.some(([key]) => key === params.get("show")) ? params.get("show") : "study";
  // Kanji are learned over years, so without a period there are all of them.
  const usual = show === "kanji" && !params.get("day") ? "all" : "month";
  const range = RANGES.some(([key]) => key === params.get("range")) ? params.get("range") : usual;
  const day = [valid(params.get("day")) ?? today, today].sort()[0];
  const zoomed = valid(params.get("from")) && valid(params.get("to")) && params.get("from") <= params.get("to");
  const [from, to] = zoomed ? [params.get("from"), params.get("to")] : period(range, day);
  const unzoom = () => go({ from: null, to: null });
  const zoom = (first, last) => go({ from: first.from, to: last.to });
  const name = periodName(range, from, to);
  const turn = (by) => go({ day: shift(range, day, by), from: null, to: null });
  const content = show === "anki" ? await (await later(() => import("./anki.js"))).ankiCharts(zoomed ? "zoom" : range, from, to, zoom, zoomed ? unzoom : null, context)
    : show === "words" ? await (await later(() => import("./words.js"))).wordCharts(from, to, zoom, zoomed ? unzoom : null, context)
    : show === "kanji" ? await (await later(() => import("./kanji.js"))).kanjiCharts(from, to, zoom, zoomed ? unzoom : null, context) : zoomed && from === to ? await oneDay(from) : !zoomed && range === "day" ? await oneDay(day) : await manyDays(range, from, to, zoom, zoomed ? unzoom : null, context);
  return [
    h("div", { class: "bar-top" },
      choices("show", "What", VIEWS, show, (value) => go({ show: value !== "study" && value })),
      choices("range", "How long", RANGES, range, (value) => go({ range: value, from: null, to: null, year: null })),
      zoomed
        ? h("div", { class: "pager" }, h("b", { id: "period" }, span(from, to)), button("Zoom Out", "zoom", unzoom, { id: "zoom-out" }))
        : h("div", { class: "pager" },
          range !== "all" && iconButton(`Earlier ${range}`, "left", () => turn(-1), { id: "earlier" }),
          h("b", { id: "period" }, name),
          range !== "all" && iconButton(`Later ${range}`, "right", () => turn(1), { id: "later", disabled: to >= today }))),
    content,
  ];
}
