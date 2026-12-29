// The shelf: every novel, game, book and show, its cover first. The page of one
// of them is in titles.js, at the same address with `?title=`.

import { asks } from "./asks.js";
import { button, choices, compact, count, dayShort, get, h, icon, later, length, num } from "./kit.js";
import { finder, inJapanese, typeOf } from "./parts.js";
import { STATUSES, addTime } from "./dialogs.js";
import { cover } from "./covers.js";

const newest = (a, b) => (a < b ? 1 : a > b ? -1 : 0);
/** A finished one is read to its end, also if nobody knows its length. */
const far = (title) => (title.status === "finished" ? 100 : title.left?.percent ?? -1);
const SORTS = {
  last: ["Last day", (a, b) => newest(a.last_day, b.last_day)],
  first: ["First day", (a, b) => newest(a.first_day, b.first_day)],
  time: ["Time", (a, b) => b.seconds - a.seconds],
  characters: ["Characters", (a, b) => b.characters - a.characters],
  speed: ["Speed", (a, b) => (b.speed ?? -1) - (a.speed ?? -1)],
  far: ["How far", (a, b) => far(b) - far(a)],
  name: ["Name", (a, b) => a.title.localeCompare(b.title, "ja")],
};

/** What they haven't said anything about is still going on. */
const GROUPS = {
  reading: ["In Progress", ({ status }) => !status || status === "reading"],
  finished: ["Finished", ({ status }) => status === "finished"],
  aside: ["Put Aside", ({ status }) => status === "paused" || status === "dropped"],
};

/** What is in the search field. It stays out of the address, which ends up in
 * the server's log. */
let search = "";
/** The address of the shelf as it was left, for the way back to it. */
let left = "/shelf";
export const wayBack = () => left;

function standing(title) {
  const day = title.status_day && dayShort(title.status_day);
  if (title.status === "finished") return h("span", { class: "ok" }, icon("check", 16), `Finished ${day}`);
  if (title.status === "paused" || title.status === "dropped") return h("span", {}, `${STATUSES[title.status]} ${day}`);
  return title.left && h("span", {}, `${num(title.left.percent)}% read`);
}

function book(title) {
  const at = far(title);
  return h("li", {}, h("a", { class: "book", id: `book-${title.id}`, href: `/shelf?title=${title.id}` },
    h("span", { class: "stand" }, cover(title, "medium")),
    // The board it stands on is as full as it is read.
    h("span", { class: `board ${at < 0 ? "bare" : ""}`, "aria-hidden": "true" }, at >= 0 && h("i", { style: { width: `${Math.min(at, 100)}%` } })),
    h("b", { class: "name", ...inJapanese(title.title) }, title.title),
    h("span", { class: "sub" }, typeOf(title)),
    standing(title),
    h("span", {}, length(title.seconds), title.characters > 0 && `, ${compact(title.characters)} characters`),
    h("span", { class: "sub" }, title.first_day === title.last_day ? `On ${dayShort(title.first_day)}` : `Started ${dayShort(title.first_day)}, last on ${dayShort(title.last_day)}`)));
}

/** “Netflix” or “Manga”: time, but no title and no cover. One line each. */
const other = (title) => h("li", {}, h("a", { class: "other", id: `book-${title.id}`, href: `/shelf?title=${title.id}` },
  h("b", { class: "name", ...inJapanese(title.title) }, title.title),
  h("span", {}, length(title.seconds)),
  h("span", { class: "sub" }, `${title.activity}, last on ${dayShort(title.last_day)}`)));

async function shelf({ params, go, reload }) {
  const { titles, only_cards } = await get(asks("/shelf", params).titles);
  left = `${location.pathname}${location.search}`;
  if (!titles.length) {
    search = "";
    return [h("section", { class: "panel start" }, h("h2", {}, "No Titles Yet"),
      h("p", { class: "empty" }, "Each novel, game, book, and show gets a place here once some time is logged with its title. The file of an app, uploaded in Settings, can bring all of them at once."),
      h("div", { class: "firsts" }, button("Add First Title", "add", () => addTime(reload), { id: "first-title" }), h("a", { class: "btn", href: "/settings", id: "to-files" }, "Open Settings")),
      h("p", { class: "empty" }, "Time in Anki is on Today, in History, and in Charts."))];
  }
  const types = [...new Set(titles.map(typeOf))].sort((a, b) => a.localeCompare(b));
  const type = types.includes(params.get("type")) ? params.get("type") : "";
  const group = Object.hasOwn(GROUPS, params.get("status") ?? "") ? params.get("status") : "";
  const sort = Object.hasOwn(SORTS, params.get("sort") ?? "") ? params.get("sort") : "last";
  const wanted = (all) => all
    .filter((title) => (!type || typeOf(title) === type) && (!group || GROUPS[group][1](title)))
    .sort(SORTS[sort][1]);
  const find = finder(wanted(titles));
  // Those without any time don't stand on the shelf, but a search finds them.
  const findMore = finder(wanted(only_cards));

  const number = h("b", {});
  const words = h("span", {});
  const place = h("div", { class: "shelves" });
  /** Each title is made once, and a search takes it from here. */
  const made = new Map();
  const once = (make) => (title) => made.get(title) ?? made.set(title, make(title)).get(title);
  function draw() {
    const more = search.trim() ? findMore(search) : [];
    const found = [...find(search), ...more];
    const whole = !more.length && found.length === titles.length;
    const seconds = found.reduce((sum, title) => sum + title.seconds, 0);
    number.textContent = num(found.length);
    words.textContent = `${whole ? (titles.length === 1 ? "title" : "titles") : `of ${count(titles.length + more.length, "title", "titles")}`}${seconds ? `, ${length(seconds)} in all` : ""}`;
    const [books, others] = [found.filter((title) => !title.general), found.filter((title) => title.general)];
    place.replaceChildren(...[
      books.length > 0 && h("div", { class: "panel" }, h("ul", { class: `shelf ${titles.length < 5 ? "few" : ""}` }, books.map(once(book)))),
      others.length > 0 && h("section", { class: "panel", id: "others" }, h("h2", {}, "Other Time"),
        h("ul", { class: "others" }, others.map(once(other)))),
      !found.length && h("p", { class: "panel empty" }, "No title fits. Search for a part of its name, or choose All."),
    ].filter(Boolean));
  }
  draw();
  const select = (name, label, options, chosen) => h("div", { class: "field" }, h("label", { for: `shelf-${name}` }, label),
    h("select", { id: `shelf-${name}`, onchange: (event) => go({ [name]: event.target.value }) }, options.map(([value, text]) => h("option", { value, selected: value === chosen }, text))));
  return [
    h("div", { class: "panel finding" }, h("p", { class: "mid tally", role: "status", id: "tally" }, number, words),
    titles.length > 1 && h("div", { class: "filters", role: "search" },
      // Always open on a PC, where app.css leaves the summary out.
      h("details", { id: "finder", open: !matchMedia("(max-width: 699px)").matches || Boolean(search || type || sort !== "last") },
        h("summary", { id: "finder-head" }, "Search, Type, and Order"),
        h("div", { class: "finder" },
          h("div", { class: "field" }, h("label", { for: "shelf-search" }, "Search"),
            h("input", { id: "shelf-search", type: "search", autocomplete: "off", value: search, oninput: (event) => {
              search = event.target.value;
              draw();
            } })),
          select("type", "Type", [["", "All"], ...types.map((name) => [name, name])], type),
          select("sort", "Sort by", Object.entries(SORTS).map(([key, [name]]) => [key, name]), sort))),
      choices("status", "Show", [["", "All"], ...Object.entries(GROUPS).map(([key, [name]]) => [key, name])], group, (value) => go({ status: value })))),
    place,
  ];
}

const titlePage = () => import("./titles.js");
export async function view(context) {
  if (context.params.has("title")) return (await later(titlePage)).titleView(context);
  // Most often a title comes next.
  setTimeout(() => titlePage().catch(() => {}), 1000);
  return shelf(context);
}
