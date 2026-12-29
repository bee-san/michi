// The page of one title: it wears its own cover, and shows how far they are on its
// road, its numbers, what it is about, and its history. The shelf leads to it.

import { MOST_SESSIONS, changed, titleOf } from "./asks.js";
import { button, count, dayLong, dayShort, daysBetween, get, h, icon, length, num, partsOf, span, store } from "./kit.js";
import { SOURCES, facts, inJapanese, newMilestones, note, sessionList } from "./parts.js";
import { joinTitle, setLength, setStatus, splitTitle, statusName } from "./dialogs.js";
import { about, kinds, otherNames } from "./covers.js";
import { add as finishBy } from "./plans.js";
import { chart, zoomHelp } from "./chart.js";
import { PER, TIME_STEPS, labelSteps, named, timeAxis } from "./charts.js";
import { overTime } from "./speed.js";
import { road } from "./road.js";
import { wall } from "./wall.js";
import { wayBack } from "./shelf.js";

/** The one large number: how far they are, or else the time it had. */
function amount(title) {
  const [first, second] = partsOf(title.seconds);
  // From a hundred hours on the minutes are only with the other numbers.
  const parts = title.left ? [[title.left.percent, "%"]] : first[0] >= 100 || !second ? [first] : [first, second];
  const said = title.left ? `${title.left.percent}% read` : `${length(title.seconds)} in all`;
  return h("p", { class: `huge amount ${title.left ? "share-of" : ""} ${parts.length === 1 && parts[0][0] < 100 ? "one" : ""}` }, h("span", { class: "vh" }, said),
    h("span", { "aria-hidden": "true" }, parts.map(([n, unit]) => h("span", {}, num(n), h("small", {}, unit)))));
}

/** What the number means, what is left, and where they stand with it. */
function standing(title, reload) {
  const { left, status } = title;
  const kind = store.activity(title.activity_id)?.builtin;
  const read = title.characters > 0 && !["watching", "listening"].includes(kind);
  const over = status === "finished" || status === "dropped";
  const when = status && `${statusName(title)} ${over ? "on" : "since"} ${dayLong(title.status_day)}`;
  return h("section", { class: "panel standing", id: "standing", "aria-label": "How far it is" },
    left ? h("p", { class: "say" }, h("b", {}, `${num(title.characters)} of ${num(title.length)} characters read.`), ` ${left.text}`)
      : h("p", { class: "say" }, status === "finished" && h("i", { class: "seal" }, icon("check", 18)),
        h("b", {}, status === "finished" ? `${when}.` : `On ${count(title.days, "day", "days")}.`),
        status === "finished" ? ` On ${count(title.days, "day", "days")} since ${dayShort(title.first_day)}.` : title.days > 1 && ` The first was ${dayLong(title.first_day)}, and the last ${title.last_day === store.today.day ? "is today" : `was ${dayLong(title.last_day)}`}.`),
    when && status !== "finished" && h("p", { class: "say" }, `${when}.`),
    left && title.length_source && h("p", { class: "sub", id: "length-source" }, `The length is from ${title.length_source.name}.`),
    read && !over && !left && h("p", { class: "sub" }, "Type in how many characters it has, and see how much is left at your own speed."),
    h("div", { class: "ways" }, button("Set Status", "goals", () => setStatus(title, reload), { id: "set-status" }),
      !over && !title.general && button("Set Finish Date", "history", () => finishBy(reload, { title }), { id: "set-finish" }),
      read && !over && button("Set Length", "ruler", () => setLength(title, reload), { id: "set-length" })));
}

const totals = (title) => h("section", { class: "panel", id: "numbers" }, h("h2", {}, "Numbers"), facts(
  ["Time", length(title.seconds), title.days > 1 && `${length(title.seconds / title.days)} on each day`],
  title.characters > 0 && ["Characters", num(title.characters)],
  title.speed !== null && ["Characters an hour", num(title.speed)],
  title.cards_mined > 0 && ["Cards mined", num(title.cards_mined)],
  title.anki && ["Cards in Anki", num(title.anki.cards), `${num(title.anki.known)} known`],
  ["Sessions", num(title.sessions), `on ${count(title.days, "day", "days")}`],
  ["First day", dayShort(title.first_day)],
  ["Last day", dayShort(title.last_day)],
  // What a source counts is said with how far they are, or in About.
  title.length !== null && !title.length_source && ["Length", num(title.length), "characters, as set here"]));

function overDays(title, { go, zoomed }) {
  const covered = daysBetween(title.from, title.to) + 1;
  const { by } = title;
  const months = (day) => Number(day.slice(0, 4)) * 12 + Number(day.slice(5, 7)) - 1;
  const rows = title.rows.map((row, i) => ({ ...row, future: row.from > store.today.day, ...named(row, by, covered), place: by === "month" ? months(row.from) : i }));
  const shared = {
    rows, column: PER[by], steps: labelSteps(by, covered),
    zoom: (first, last) => go({ from: first.from, to: last.to, sessions: null }),
    unzoom: zoomed && (() => go({ from: null, to: null, sessions: null })),
  };
  const time = rows.reduce((sum, row) => sum + row.seconds, 0);
  const some = rows.some((row) => row.speed !== null);
  return [
    zoomed && h("div", { class: "bar-top" }, h("div", { class: "pager" }, h("b", { id: "period" }, span(title.from, title.to)), button("Zoom Out", "zoom", shared.unzoom, { id: "zoom-out" }))),
    chart({
      ...shared,
      id: "title-time",
      title: `Time per ${PER[by]}`,
      sub: `${length(time)}${zoomed ? " in these days" : ""}`,
      value: (row) => (row.future ? null : row.seconds),
      sizes: TIME_STEPS,
      axis: timeAxis,
      tell: (row) => row.future ? [["", "still to come"]] : [
        ["", row.seconds ? length(row.seconds) : "nothing"],
        ...(row.characters ? [["Characters", num(row.characters)]] : []),
        ...(row.cards_mined ? [["Cards mined", num(row.cards_mined)]] : []),
      ],
      columns: [
        [PER[by], (row) => row.name],
        ["Time", (row) => length(row.seconds)],
        ...(title.characters ? [["Characters", (row) => num(row.characters)]] : []),
        ...(title.cards_mined ? [["Cards Mined", (row) => num(row.cards_mined)]] : []),
      ],
      empty: "No time with this title in these days.",
    }),
    some && overTime(title, { rows: title.rows, faster: null }, { ...shared, sub: "Characters an hour in this title." }),
  ];
}

function names(title, reload) {
  const from = (name) => name.sources.map((source) => SOURCES[source] ?? source).join(", ");
  const others = title.names.filter((name) => name.id !== title.id);
  const item = (name) => h("li", {},
    h("span", { class: "what" }, h("b", inJapanese(name.title), name.title), h("span", { class: "sub" }, `${name.activity}, ${from(name)}, ${length(name.seconds)}`)),
    name.id !== title.id && button("Split Off", "split", () => splitTitle(title, name, reload).catch((problem) => note(problem.message)), { id: `split-${name.id}`, "aria-label": `Split off ${name.title} (${name.activity})` }));
  return h("details", { class: "panel", id: "names" }, h("summary", {}, others.length ? `Names (${num(title.names.length)})` : "Names"),
    h("ul", { class: "plain-list names" }, title.names.map(item)),
    h("p", { class: "sub" }, "If it is also here under another name or from another app, join them to one title. You can split them again."),
    h("div", { class: "after" }, button("Join", "join", () => joinTitle(title, reload), { id: "join" })));
}

/** The sessions, and a button that puts the next ones below them. */
function sittings(title, some, { zoomed, many }, { mark, reload }) {
  const { sessions_in_all: all } = some;
  const shown = some.sessions.slice(0, many);
  const had = new Set(shown.map(({ id }) => id));
  const list = sessionList(shown, title.title, reload);
  const add = async (event) => {
    const pressed = event.currentTarget;
    many = Math.min(many + 100, MOST_SESSIONS);
    try {
      const { listed } = titleOf(new URL(changed({ sessions: many }), location.href).searchParams);
      const next = (await get(listed)).sessions.filter(({ id }) => !had.has(id));
      for (const { id } of next) had.add(id);
      list.append(...sessionList(next, title.title, reload).children);
      mark({ sessions: many });
      if (had.size >= Math.min(all, MOST_SESSIONS)) pressed.remove();
    } catch (problem) {
      many -= 100;
      note(problem.message);
    }
  };
  return h("section", { class: "panel" }, h("h2", {}, "Sessions", h("span", { class: "sub" }, ` ${num(all)}${zoomed ? " in these days" : ""}`)),
    shown.length ? list : h("p", { class: "empty" }, "None in these days."),
    shown.length < Math.min(all, MOST_SESSIONS) && button("Show More", "add", add, { id: "more-sessions" }));
}

export async function titleView({ params, go, mark, reload }) {
  const { zoomed, many, ...asked } = titleOf(params);
  const [title, whole, some] = await Promise.all([get(asked.title), get(asked.whole), asked.some && get(asked.some)]);
  // One day has nothing to compare.
  const charts = title.days > 1 && overDays(title, { go, zoomed });
  return {
    title: title.title,
    wall: wall(title),
    colours: title.colours,
    nodes: [
      h("div", { class: "back" }, h("a", { class: "btn plain", href: wayBack(), id: "all-titles" }, icon("left"), "All Titles")),
      h("div", { class: "naming" }, otherNames(title), h("p", { class: "sub" }, kinds(title))),
      amount(title),
      newMilestones(store.today.milestones_new.filter((milestone) => milestone.key.startsWith("finished:"))),
      standing(title, reload),
      road(title, whole.sessions, whole.sessions_in_all - whole.sessions.length),
      about(title, reload),
      totals(title),
      charts,
      charts && zoomHelp(),
      sittings(title, some || whole, { zoomed, many }, { mark, reload }),
      names(title, reload),
    ],
  };
}
