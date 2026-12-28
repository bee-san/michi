// What every page uses: making elements, calling the API, and writing numbers,
// times and days the way Michi writes them.

/* ---------- Elements ---------- */

/** Keeps a number and its unit on one line. */
const together = (text) => text.replace(/(\d) (?=(h|min|s)\b)/g, "$1\u00a0");

function fill(element, props, children) {
  for (const [name, value] of Object.entries(props ?? {})) {
    if (value === undefined || value === null || value === false) continue;
    if (name.startsWith("on")) element.addEventListener(name.slice(2), value);
    // Set through the style object, because the page's policy refuses style attributes.
    else if (name === "style") for (const [key, v] of Object.entries(value)) element.style.setProperty(key, v);
    else if (name === "value") element.value = value;
    else element.setAttribute(name, value === true ? "" : value);
  }
  // Text stays text: a title from another app can't become HTML.
  const shown = children.flat(9).filter((child) => child !== undefined && child !== null && child !== false);
  element.append(...shown.map((child) => (typeof child === "string" ? together(child) : child)));
  return element;
}

export const h = (tag, props, ...children) => fill(document.createElement(tag), props, children);
export const svg = (tag, props, ...children) =>
  fill(document.createElementNS("http://www.w3.org/2000/svg", tag), props, children);

export const ICONS = {
  today: "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8M12 3v2M12 19v2M3 12h2M19 12h2M5.600 5.600 7 7M17 17l1.400 1.400M18.400 5.600 17 7M7 17l-1.400 1.400",
  shelf: "M3 20.500h18M5 17V5h4v12zM9 17V8h4v9zM14.200 8.300l3.700-1 2.600 9.200-3.700 1z",
  goals: "M6 21V4M6 5h11l-2.500 3.500L17 12H6",
  history: "M6 5h12a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2M4 10h16M8.500 3v4M15.500 3v4",
  charts: "M5 20V11M10 20V5M15 20v-7M20 20V8",
  settings: "M4 7h9M17 7h3M4 12h3M11 12h9M4 17h7M15 17h5M15 5v4M9 10v4M13 15v4",
  add: "M12 5v14M5 12h14",
  play: "M8 5.500v13l10-6.500z",
  stop: "M7 7h10v10H7z",
  trash: "M5 7h14M10 4h4M7 7l1 13h8l1-13M10.500 11v5M13.500 11v5",
  pencil: "M5 19l1-4L16 5l3 3L9 18zM14 7l3 3",
  check: "M5 12.500l4.500 4.500L19 7.500",
  table: "M4 5h16v14H4zM4 10h16M4 14.500h16M10 5v14",
  left: "M14.500 6 8.500 12l6 6",
  right: "M9.500 6l6 6-6 6",
  undo: "M8 5 4 9l4 4M4 9h10a5 5 0 0 1 0 10H9",
  close: "M6 6l12 12M18 6 6 18",
  flame: "M12 3c.500 3.500 5.500 5.500 5.500 11a5.500 5.500 0 0 1-11 0c0-2.500 1.300-4 2.500-5.200.300 1.700 1 2.500 1.800 2.700C10.500 8.500 10.800 5.500 12 3z",
  star: "M12 4l2.400 5 5.600.700-4.100 3.800 1.100 5.500-5-2.700-5 2.700 1.100-5.500L4 9.700 9.600 9z",
  warning: "M12 4 2.500 20h19zM12 10v4.500M12 17.200v.100",
  upload: "M12 16V5M7.500 9 12 4.500 16.500 9M5 19h14",
  reload: "M19 12a7 7 0 1 1-2-5M17 3v4h-4",
  archive: "M4 5h16v4H4zM5.500 9v10h13V9M10 13h4",
  none: "M6 12h12",
  zoom: "M10.500 5a5.500 5.500 0 1 0 0 11 5.500 5.500 0 0 0 0-11M14.500 14.500 20 20M8 10.500h5",
  picture: "M5 5h14v14H5zM5 16l4-4 3 3 3-3 4 4M9.500 8.500v.100",
  search: "M10.500 4.500a6 6 0 1 0 0 12 6 6 0 0 0 0-12M15 15l5 5",
  ruler: "M3 8.500h18v7H3zM7 8.500v3M11 8.500v4M15 8.500v3M19 8.500v3",
  join: "M4 6c5 0 5 6 9 6h7M4 18c5 0 5-6 9-6M16.500 8.500 20 12l-3.500 3.500",
  split: "M4 12h6c4 0 4-6 10-6M10 12c4 0 4 6 10 6M17 3l3 3-3 3M17 15l3 3-3 3",
  // Activities
  anki: "M9.500 4h8A1.500 1.500 0 0 1 19 5.500v11a1.500 1.500 0 0 1-1.500 1.500h-8A1.500 1.500 0 0 1 8 16.500v-11A1.500 1.500 0 0 1 9.500 4M5 7.500V19a1.500 1.500 0 0 0 1.500 1.500H15",
  visual_novels: "M3.500 5h17v14h-17zM6.500 13.500h11M6.500 16h7",
  reading: "M12 6.500C10 5 7 4.600 4 5v13c3-.400 6 0 8 1.500 2-1.500 5-1.900 8-1.500V5c-3-.400-6 0-8 1.500zM12 6.500v13",
  watching: "M5.500 7h13a2 2 0 0 1 2 2v7.500a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2V9a2 2 0 0 1 2-2M8.500 3.500 12 7l3.500-3.500M8 21h8",
  listening: "M4.500 15v-3a7.500 7.500 0 0 1 15 0v3M4.500 14h3v6h-3zM16.500 14h3v6h-3z",
  study: "M12 5 2.500 9.500 12 14l9.500-4.500zM6.500 11.500V16c3 2.500 8 2.500 11 0v-4.500",
  other: "M5 5h6l8.500 8.500-6 6L5 11zM8.500 8.500v.100",
};

export const icon = (name, size = 20) =>
  svg("svg", { class: "ic", width: size, height: size, viewBox: "0 0 24 24", "aria-hidden": "true" },
    svg("path", { d: ICONS[name] ?? ICONS.other }));

/** A button with an icon and a label. */
export const button = (label, iconName, onclick, props = {}) =>
  h("button", { type: "button", ...props, class: `btn ${props.class ?? ""}`, onclick }, iconName && icon(iconName), h("span", {}, label));

/** A button with only an icon. The label is its name and its tooltip. */
export const iconButton = (label, iconName, onclick, props = {}) =>
  h("button", { type: "button", "aria-label": label, title: label, ...props, class: `icbtn ${props.class ?? ""}`, onclick }, icon(iconName));

/** A row of choices, of which one is always on. */
export function choices(name, legend, options, chosen, onchoose) {
  return h("fieldset", { class: "seg" }, h("legend", { class: "vh" }, legend),
    options.map(([value, label]) => h("label", {},
      h("input", { type: "radio", id: `${name}-${value}`, name, value, checked: value === chosen, onchange: () => onchoose(value) }),
      h("span", {}, label))));
}

/* ---------- The API ---------- */

/** Something that went wrong, as a sentence that says what to do. */
export class Problem extends Error {
  constructor(message, status, field) {
    super(message);
    this.status = status;
    this.field = field;
  }
}

const SILENT = "Michi isn’t answering. Check that this device can reach it, then try again.";
const OLD_PAGE = "This page is out of date. Reload it to go on.";

export async function call(method, path, body) {
  const upload = body instanceof FormData;
  let response, answer;
  try {
    response = await fetch(`/api/v1${path}`, {
      method,
      body: body === undefined || upload ? body : JSON.stringify(body),
      headers: body === undefined || upload ? {} : { "Content-Type": "application/json" },
    });
    answer = await response.json();
  } catch {
    // No connection, or a proxy that answered in Michi's place.
    throw new Problem(SILENT, response?.status ?? 0);
  }
  if (response.ok) return answer;
  if (response.status === 401) throw new Problem(OLD_PAGE, 401);
  throw new Problem(answer.error, response.status, answer.field);
}
export const get = (path) => call("GET", path);

/** A script that only some pages need: `later(() => import("./anki.js"))`. */
export async function later(script) {
  try {
    return await script();
  } catch (mistake) {
    // Michi was updated while this page was open, or there is no connection.
    const there = await fetch(import.meta.url, { cache: "no-store" }).then((answer) => answer.ok, () => null);
    if (there) throw mistake;
    throw there === null ? new Problem(SILENT, 0) : new Problem(OLD_PAGE, 401);
  }
}

/* ---------- What the pages share ---------- */

export const store = {
  /** The last answer of /today. */
  today: null,
  /** When that was, by this page's own clock. */
  readAt: 0,
  activities: [],
  activity: (id) => store.activities.find((activity) => activity.id === id),
};

/** The server's time in milliseconds, which a wrong clock here can't change. */
export const now = () => Date.parse(store.today.now) + performance.now() - store.readAt;

/** What this browser remembers to fill in next time. */
export const memory = {
  read: () => {
    try {
      return JSON.parse(localStorage.getItem("michi-last")) ?? {};
    } catch {
      return {};
    }
  },
  write: (changes) => localStorage.setItem("michi-last", JSON.stringify({ ...memory.read(), ...changes })),
};

/* ---------- Numbers and lengths ---------- */

const digits = new Intl.NumberFormat("en-GB");
const short = new Intl.NumberFormat("en-GB", { notation: "compact", maximumFractionDigits: 1 });
export const num = (n) => digits.format(n);
export const compact = (n) => (Math.abs(n) >= 10000 ? short.format(n) : num(n));
export const count = (n, one, more) => `${num(n)} ${n === 1 ? one : more}`;
export const signed = (n) => (n > 0 ? `+${num(n)}` : n < 0 ? `−${num(-n)}` : "0");

/** [[2, "h"], [10, "min"]]. Rounded down, like the server's sentences. */
export function partsOf(seconds) {
  if (seconds > 0 && seconds < 60) return [[Math.floor(seconds), "s"]];
  const minutes = Math.floor(seconds / 60);
  const parts = [[Math.floor(minutes / 60), "h"], [minutes % 60, "min"]].filter(([n]) => n > 0);
  return parts.length ? parts : [[0, "min"]];
}
export const length = (seconds) => partsOf(seconds).map(([n, unit]) => `${num(n)} ${unit}`).join(" ");
export const minutes = (n) => length(n * 60);

/** A length in large digits with small units. */
export const bigLength = (seconds) =>
  partsOf(seconds).map(([n, unit], i) => [i > 0 && " ", num(n), h("span", { class: "u" }, ` ${unit}`)]);

/* ---------- Days and times ---------- */

// Days are texts such as “2026-12-18”. They become dates only to be written
// or counted, and always in UTC, so the browser's own time zone can't move one.
const date = (day) => new Date(`${day}T12:00:00Z`);
export const addDays = (day, n) => new Date(date(day).getTime() + n * 86400000).toISOString().slice(0, 10);
export const daysBetween = (from, to) => Math.round((date(to) - date(from)) / 86400000);
export const monday = (day) => addDays(day, -((date(day).getUTCDay() + 6) % 7));
export const monthStart = (day) => `${day.slice(0, 7)}-01`;
export const addMonths = (day, n) => {
  const start = date(monthStart(day));
  start.setUTCMonth(start.getUTCMonth() + n);
  return start.toISOString().slice(0, 10);
};
export const monthEnd = (day) => addDays(addMonths(day, 1), -1);

const writer = (options) => {
  const format = new Intl.DateTimeFormat("en-GB", { timeZone: "UTC", ...options });
  // British English writes “Sept”, unlike every other short month.
  return (day) => format.format(date(day)).replace("Sept ", "Sep ").replace(/Sept$/, "Sep").replace(",", "");
};
const withoutYear = { weekday: "long", day: "numeric", month: "long" };
const thisYear = (day) => !store.today || store.today.day.slice(0, 4) === day.slice(0, 4);
const longDay = [writer({ ...withoutYear, year: "numeric" }), writer(withoutYear)];
const shortDay = [writer({ day: "numeric", month: "short", year: "numeric" }), writer({ day: "numeric", month: "short" })];

/** “Friday 18 December”, with the year if it isn't this one. */
export const dayLong = (day) => longDay[+thisYear(day)](day);
/** “18 Dec”, on one line. */
export const dayShort = (day) => shortDay[+thisYear(day)](day).replaceAll(" ", "\u00a0");
export const weekday = writer({ weekday: "short" });
export const monthName = writer({ month: "long", year: "numeric" });
export const monthShort = writer({ month: "short" });
export const dayNumber = (day) => String(Number(day.slice(8)));
/** “Friday 18 December”, “14 – 20 Dec” or “30 Nov – 6 Dec”. */
export const span = (from, to) =>
  from === to ? dayLong(from) : `${from.slice(0, 7) === to.slice(0, 7) ? `${dayNumber(from)}\u00a0–\u00a0` : `${dayShort(from)} – `}${dayShort(to)}`;

/** The clock time where they were, which is what the API writes. */
export const clock = (moment) => moment.slice(11, 16);
export const moment = (text) => `${dayShort(text.slice(0, 10))}, ${clock(text)}`;
