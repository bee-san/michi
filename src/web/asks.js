// What each page asks the server for, and asking ahead: a page's calls go out all at
// once, before its other scripts are here and before /today has said which day it is, or
// when a link to it is about to be pressed. This file runs first and needs only days.js.
//
// The pages take their paths from here too. A path that was asked for ahead and isn't the
// one that the page wants after all is left lying, and the page asks for its own.

import { addDays, addMonths, daysBetween, monday, monthEnd, monthStart } from "./days.js";

const isDay = (text) => /^\d{4}-\d\d-\d\d$/.test(text);

/* ---------- The pages ---------- */

/** How many months Today shows. */
export const months = () => (matchMedia("(max-width: 699px)").matches ? 6 : 12);
/** The first and the last day they have, up to a day. */
export const yearDays = (until) => [monthStart(addMonths(until, 1 - months())), until];

/** How many weeks of recaps they have asked for. They stay when the page is drawn again. */
export const recaps = { wanted: 9, atOnce: 60 };

/** One bar for each day, week or month, so that there are never too many. */
export const unitFor = (days) => (days <= 93 ? "day" : days <= 800 ? "week" : "month");

const SHOWS = ["study", "anki", "words", "kanji"];
const RANGES = ["day", "week", "month", "year", "all"];
const KANJI_BY = ["grade", "jlpt", "common"];
/** So many titles are listed on Charts. */
const LISTED = 12;
const one = (list, text, usual) => (list.includes(text) ? text : usual);

/** The first and last day of the period a day is in. */
function period(range, day, { day: today, first }) {
  switch (range) {
    case "day": return [day, day];
    case "week": return [monday(day), addDays(monday(day), 6)];
    case "month": return [monthStart(day), monthEnd(day)];
    case "year": return [`${day.slice(0, 4)}-01-01`, `${day.slice(0, 4)}-12-31`];
    default: return [first && first < today ? first : today, today];
  }
}

/** What an address of Charts means. `year` is the one whose days are shown: that of the
 * page, or over all of the time the one that was turned to. Shorter periods have none. */
export function chartsOf(params, now) {
  const show = one(SHOWS, params.get("show"), "study");
  // Kanji are learned over years, so without a period there are all of them.
  const range = one(RANGES, params.get("range"), show === "kanji" && !params.get("day") ? "all" : "month");
  const day = [isDay(params.get("day")) ? params.get("day") : now.day, now.day].sort()[0];
  const zoomed = isDay(params.get("from")) && isDay(params.get("to")) && params.get("from") <= params.get("to");
  const [from, to] = zoomed ? [params.get("from"), params.get("to")] : period(range, day, now);
  let year = null;
  if (!zoomed && range === "year") year = Number(from.slice(0, 4));
  if (!zoomed && range === "all") {
    const [asked, first, last] = [params.get("year"), Number(from.slice(0, 4)), Number(now.day.slice(0, 4))];
    year = /^\d{4}$/.test(asked) ? Math.min(Math.max(Number(asked), first), last) : last;
  }
  return { show, range, day, zoomed, from, to, year };
}

function charts(params, now) {
  const { show, range, zoomed, from, to, year } = chartsOf(params, now);
  const covered = daysBetween(from, to) + 1;
  const asked = `by=${unitFor(covered)}&from=${from}&to=${to}`;
  if (show === "anki") return { answer: `/stats/anki?${asked}`, coming: "/anki/coming", cards: "/anki/cards" };
  // Words can go back further than the log, if a file did. Only the first answer says so.
  if (show === "words") return range === "all" && !zoomed ? { first: `/stats/words?by=month&from=${now.day}&to=${now.day}` } : { answer: `/stats/words?${asked}` };
  if (show === "kanji") return { all: `/kanji?by=${one(KANJI_BY, params.get("by"), "grade")}`, time: `/stats/kanji?${asked}` };
  if (from === to && (zoomed || range === "day")) {
    return { answer: `/days/${from}`, both: `/stats/series?by=day&from=${addDays(from, -1)}&to=${from}`, titles: `/stats/series?by=day&from=${from}&to=${from}&titles=${LISTED}` };
  }
  const whole = range === "all" && !zoomed;
  return {
    sum: `/stats/summary?${zoomed ? `from=${from}&to=${to}` : `range=${range}&anchor=${to < now.day ? to : now.day}`}`,
    series: `/stats/series?${asked}&titles=${LISTED}`,
    speed: `/stats/speed?${asked}`,
    // Two weeks are the least for a habit, and only a year or more has bests.
    habits: (covered >= 14 || year) && `/stats/habits?${[!whole && `from=${from}&to=${to}`, year && `year=${year}`].filter(Boolean).join("&")}`,
  };
}

/** Which days Today shows, and which day and month History does. */
export const untilOf = (params, { day }) => (isDay(params.get("until")) && params.get("until") < day ? params.get("until") : day);
export function historyOf(params, { day: today }) {
  const day = isDay(params.get("day")) && params.get("day") <= today ? params.get("day") : today;
  // The month that was turned to, or the one of the day.
  const turned = /^\d{4}-\d\d$/.test(params.get("month")) ? `${params.get("month")}-01` : monthStart(day);
  return { day, first: turned > today ? monthStart(today) : turned };
}

/** What stands in the address for Wrapped: “2026”, “2026-12”, “all”, or two days. */
export const wrapped = (time) => {
  if (time === "all") return "/wrapped?range=all";
  if (/^\d{4}$/.test(time)) return `/wrapped?range=year&anchor=${time}-01-01`;
  if (/^\d{4}-\d\d$/.test(time)) return `/wrapped?range=month&anchor=${time}-01`;
  const [from, to] = time.split("_");
  return `/wrapped?from=${encodeURIComponent(from)}&to=${encodeURIComponent(to ?? from)}`;
};

const FEW_SESSIONS = 20;
/** As many as the server sends at once. */
export const MOST_SESSIONS = 1000;
/** The page of a title. `many` is how many sessions it lists. Only what looks like an ID
 * goes into the address of a call. */
export function titleOf(params) {
  const id = /^[0-9a-f]{16}$/.test(params.get("title")) ? params.get("title") : "0";
  const [from, to] = ["from", "to"].map((name) => (isDay(params.get(name)) ? params.get(name) : null));
  const zoomed = Boolean(from && to && from <= to);
  const days = zoomed ? `from=${from}&to=${to}` : "";
  const many = Math.min(Math.max(Number.parseInt(params.get("sessions"), 10) || FEW_SESSIONS, 1), MOST_SESSIONS);
  const sessions = `/titles/${id}/sessions?most=`;
  // The road is always the whole one, and needs only a few words on each sitting.
  const listed = `${sessions}${many}${days && `&${days}`}`;
  return { zoomed, many, listed, title: `/titles/${id}?${days}`, whole: `${sessions}${MOST_SESSIONS}&whole=${zoomed ? 1 : many}`, some: zoomed && listed };
}

const series = (from, to) => `/stats/series?by=day&from=${from}&to=${to}`;

/** The calls of each page by name. `now` is today with the first day of the log. */
const PAGES = {
  "/": (params, now) => {
    const until = untilOf(params, now);
    return { goals: "/goals", year: series(...yearDays(until)), lately: until !== now.day && series(addDays(monday(now.day), -7), now.day) };
  },
  "/shelf": (params) => {
    if (!params.has("title")) return { titles: "/titles" };
    const { title, whole, some } = titleOf(params);
    return { title, whole, some };
  },
  "/goals": (params, { day }) => ({
    goals: "/goals", milestones: "/milestones", achievements: "/achievements", week: "/stats/summary?range=week",
    recaps: `/recaps?most=${Math.min(recaps.wanted, recaps.atOnce)}`, days: series(addDays(day, -29), day), wrapped: params.get("wrapped") && wrapped(params.get("wrapped")),
  }),
  "/achievements": () => ({ achievements: "/achievements" }),
  "/history": (params, now) => {
    const { day, first } = historyOf(params, now);
    return { month: `${series(first, monthEnd(first))}&titles=50`, answer: `/days/${day}`, week: `/stats/summary?range=week&anchor=${day}`, whole: `/stats/summary?range=month&anchor=${day}` };
  },
  "/charts": charts,
  "/settings": () => ({ settings: "/settings", sources: "/ingest/status", devices: "/devices", decks: "/anki/decks", types: "/anki/note-types", health: "/health", lines: "/lines" }),
};
export const asks = (page, params, now) => PAGES[page](params, now);

/* ---------- Asking ahead ---------- */

/** So long an answer that was asked for ahead is still new, in milliseconds. */
const NEW = 5000;
/** What is on its way or has come, by path: `{ at, answer, stop }`, where `at` is when it
 * came. */
const begun = new Map();
/** The answers that the open page is drawn from, by path. Another day, order or range of the
 * same page needs most of them again. */
const shown = new Map();
/** So long they serve for that, in milliseconds: as long as Today stands before it asks again. */
const STANDS = 60000;
/** Goes up with each change. What was asked for before one doesn't stand after it. */
export let era = 0;
/** When an answer of /today came, which was before now if it was asked for ahead. */
const came = new WeakMap();
export const cameAt = (answer) => came.get(answer) ?? performance.now();

const old = ({ at }) => at !== undefined && performance.now() - at > NEW;

/** Reads an answer of the API: `{ response, answer }`. Without an `answer` it was no JSON. */
export async function read(path, options) {
  const response = await fetch(`/api/v1${path}`, options);
  const answer = await response.json().catch(() => undefined);
  if (answer && typeof answer === "object") came.set(answer, performance.now());
  return { response, answer };
}

function begin(path) {
  const leaving = new AbortController();
  const mine = { answer: read(path, { signal: leaving.signal }), stop: () => leaving.abort() };
  begun.set(path, mine);
  // One that fails is asked for again by whoever needs it.
  mine.answer.then(() => (mine.at = performance.now()), () => begun.get(path) === mine && begun.delete(path));
}

/** What was asked for ahead, once, or nothing. */
export function taken(path) {
  const mine = begun.get(path);
  begun.delete(path);
  return mine && !old(mine) ? mine.answer : null;
}

const there = (answer) => ({ at: performance.now(), answer: Promise.resolve({ response: { ok: true, status: 200 }, answer }) });

/** Something is being changed, so what came before that is out of date. */
export function forget() {
  era++;
  begun.clear();
  shown.clear();
}
// While they are in an app, it may send something.
addEventListener("blur", () => shown.clear());

/** The page is drawn from this answer, which was asked for in the era `since`. */
export const used = (path, answer, since) => since === era && shown.set(path, answer);

/** What came together with the answer to a change, by path, for the page that is drawn next. */
export function bring(answers) {
  for (const [path, answer] of Object.entries(answers)) {
    came.set(answer, performance.now());
    begun.set(path, there(answer));
  }
}

/** What they saw last of /today: which day it is, until when, the first of the log, and
 * how far the server's clock is from this one. */
const KEPT = "michi-day";
export function remember({ now, day, ends_at: ends, first_day: first }) {
  const by = Math.round((Date.parse(now) - Date.now()) / 60000) * 60000;
  const text = JSON.stringify({ day, ends, first, by });
  if (localStorage.getItem(KEPT) !== text) localStorage.setItem(KEPT, text);
}
function known() {
  try {
    const { day, ends, first, by } = JSON.parse(localStorage.getItem(KEPT));
    const since = Date.now() + by - Date.parse(ends);
    return { first, day: since < 0 ? day : addDays(day, 1 + Math.floor(since / 86400000)) };
  } catch {
    // Nothing yet, or from another version. The day of this clock is the best guess, and
    // like Michi's it goes on until 4 at night.
    return { day: new Date(Date.now() - new Date().getTimezoneOffset() * 60000 - 4 * 3600000).toISOString().slice(0, 10) };
  }
}

/** All that a page needs, or nothing if there is no page at this address. */
export function pathsOf(address) {
  const { pathname, searchParams } = new URL(address, location.href);
  return PAGES[pathname] && ["/today", "/activities", ...Object.values(PAGES[pathname](searchParams, known())).filter(Boolean)];
}

/** Whether the answers of the open page still stand. Not once its day is over. */
const stands = (path) => shown.has(path) && performance.now() - came.get(shown.get(path)) < STANDS && shown.get("/today")?.day === known().day;

/** Asks for all that a page needs, and says what it began. What is on its way already
 * isn't asked for twice, and with `same` neither is what the open page has. */
function askFor(address, same) {
  for (const [path, one] of begun) if (old(one)) begun.delete(path);
  const missing = (pathsOf(address) ?? []).filter((path) => !begun.has(path) && !(same && stands(path)));
  missing.forEach(begin);
  return missing;
}

/** What was begun for the link that they point at. */
let maybe = [];
/** The same for the page that is opened now. Nothing ends what it needs. With `same` it is
 * the open one, of which they turned a part. */
export function ahead(address, same = false) {
  maybe = [];
  if (same) for (const path of pathsOf(address) ?? []) if (!begun.has(path) && stands(path)) begun.set(path, there(shown.get(path)));
  if (!same) shown.clear();
  askFor(address);
}

/** The same for a link that may be pressed. What the one before it began and nobody has
 * taken since ends here, so that a pointer on its way over many links asks for one page. */
export function about(address) {
  const wanted = pathsOf(address);
  if (!wanted) return;
  const same = new URL(address, location.href).pathname === location.pathname;
  const before = maybe.filter((path) => begun.has(path) && begun.get(path).at === undefined);
  for (const path of before) {
    if (wanted.includes(path)) continue;
    begun.get(path).stop();
    begun.delete(path);
  }
  maybe = [...before.filter((path) => begun.has(path)), ...askFor(address, same)];
}

/** This address with something else after the “?”. What is empty goes out of it. */
export function changed(changes) {
  const params = new URLSearchParams(location.search);
  for (const [name, value] of Object.entries(changes)) value ? params.set(name, value) : params.delete(name);
  return `${location.pathname}${params.size ? `?${params}` : ""}`;
}

ahead(location.href);
