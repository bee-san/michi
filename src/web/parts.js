// Pieces that more than one page shows.

import { call, change, clock, count, h, button, icon, iconButton, length, minutes, num, partsOf, dayLong, dayShort, addDays, span, store, svg } from "./kit.js";
import { editEntry } from "./dialogs.js";
import { cover } from "./covers.js";
import { badge } from "./badges.js";

/* ---------- Notes at the bottom ---------- */

let noteTimer;

/** A short message, with one thing to do about it. It leaves after 12 seconds,
 * unless the pointer or the focus is on it. */
export function note(text, action) {
  const place = document.getElementById("note");
  clearTimeout(noteTimer);
  if (!text) return place.replaceChildren();
  const close = () => place.replaceChildren();
  const leave = () => {
    clearTimeout(noteTimer);
    noteTimer = setTimeout(() => (place.matches(":hover, :focus-within") ? leave() : close()), 12000);
  };
  const act = action && button(action.label, action.icon ?? "undo", async () => {
    close();
    try {
      await action.run();
    } catch (problem) {
      // It stays on offer.
      note(problem.message, action);
    }
  }, { class: "plain", id: "note-action" });
  place.replaceChildren(h("div", { class: "note" }, h("span", {}, text), act, iconButton("Close", "close", close)));
  leave();
}

/* ---------- Bars and activities ---------- */

/** A bar that is full at 1. The label says the same in words. */
export const bar = (share, label, colour) =>
  h("div", { class: `bar ${colour ?? ""}`, role: "img", "aria-label": label },
    h("span", { style: { width: `${Math.min(Math.max(share, 0), 1) * 100}%` } }));

/** One of the eight colours of charts, each with a pattern of its own, so that
 * nobody has to tell two colours apart. The patterns are in index.html. */
export const swatch = (slot) => svg("svg", { class: `swatch c${slot}`, width: 20, height: 20, viewBox: "0 0 20 20", "aria-hidden": "true" },
  svg("rect", { class: "plain", width: 20, height: 20, rx: 5 }), svg("rect", { width: 20, height: 20, rx: 5, style: { fill: `url(#weave-${slot})` } }));
export const slotOf = (activity) => activity?.colour ?? 7;

/** On Today an activity has a tone of the page's own colours. It is always the
 * same one, and the sign and the name are next to it. */
export const toneOf = (activity) => `t${activity?.colour ?? 7}`;
export const sign = (activity, size = 20) =>
  h("i", { class: `sign ${toneOf(activity)}`, "aria-hidden": "true" }, icon(store.activity(activity.id)?.builtin ?? "other", size));

/** What stands next to a name: its small cover with the sign of the activity
 * in the corner, or only the sign if there is no cover. */
export function thumb({ cover, activity_id }) {
  const activity = store.activity(activity_id);
  const mark = activity?.builtin ?? "other";
  // On Today it is the colour that the activity has in the bar of the day.
  const tone = toneOf(activity);
  const bare = () => h("span", { class: `thumb bare ${tone}` }, icon(mark, 24));
  if (!cover) return bare();
  const picture = h("img", { loading: "lazy", decoding: "async", width: 44, height: 62, alt: "", src: cover.small });
  const box = h("span", { class: "thumb" }, picture, h("i", { class: tone }, icon(mark, 14)));
  picture.addEventListener("error", () => box.replaceWith(bare()));
  return box;
}

/** Two arrows, and between them what they turn. Each is [name, act, props]. */
export const pager = (what, before, after) => h("div", { class: "pager" },
  iconButton(before[0], "left", before[1], before[2]), h("span", {}, what), iconButton(after[0], "right", after[1], after[2]));

/** Whether a day reached a goal that it had. For the server, a minute is enough
 * on a day without one. */
export const atGoal = (row) => Boolean(row?.target && row.days_at_goal);

/** How full a day is: up to its own goal, or else next to the longest of the
 * days without one. */
export const longestOf = (rows) => Math.max(3600, ...rows.filter((row) => !row.target).map((row) => row.seconds));
export const shareOf = (row, longest) => Math.min(1, row.seconds / (row.target ? row.target * 60 : longest));

/** What can truly be said about the goal over several days: only of those that
 * had one. `days` is `{ set, reached }` from the API. */
export const goalDays = ({ set, reached }) => (set ? `${num(reached)} of ${count(set, "day", "days")}` : null);

/** The time of each activity to scale, up to the goal or beyond it. */
export function dayBar({ activities, seconds, goal }) {
  const target = (goal?.target ?? 0) * 60;
  const whole = Math.max(target, seconds, 1);
  const part = (n) => `${(n / whole) * 100}%`;
  return [
    h("div", { class: "day-bar", "aria-hidden": "true" },
      h("div", { class: "parts" }, activities.map((activity) => h("i", { class: toneOf(activity), style: { "flex-basis": part(activity.seconds) } }))),
      // At its end the bar says it already.
      target > 0 && seconds > target * 1.04 && h("span", { class: `goal-at ${target < whole * 0.25 ? "early" : ""}`, style: { left: part(target) } }, h("span", {}, `${minutes(goal.target)} goal`))),
    h("ul", { class: "kinds" }, activities.map((activity) => h("li", {}, sign(activity, 18), h("span", {}, activity.name), " ", h("b", {}, length(activity.seconds))))),
  ];
}

/** Titles as covers next to each other, each with its time and what `more`
 * says. They lead to their pages. */
export const covers = (titles, more = () => null) => h("ul", { class: "went" }, titles.map((title) =>
  h("li", {}, h("a", { class: "book", href: `/shelf?title=${title.id}` },
    h("span", { class: "stand" }, cover(title, "medium")),
    h("b", { class: "name", ...inJapanese(title.title) }, title.title),
    title.seconds !== undefined && h("span", {}, length(title.seconds)), more(title)))));

export const facts = (...rows) =>
  h("dl", { class: "facts" }, rows.filter(Boolean).map(([name, value, more]) =>
    h("div", {}, h("dt", {}, name), h("dd", {}, value), more && h("dd", { class: "sub" }, more))));

export const done = (text) => h("p", { class: "ok" }, icon("check", 18), text);

/** Numbers that matter, each with its unit: `[[2, "h"], [10, "min"]]`, and
 * words after them. */
export const mid = (figures, ...words) => h("p", { class: "mid" }, figures.map(([n, unit]) => h("b", {}, num(n), unit && h("small", {}, ` ${unit}`))), words);
export const midTime = (seconds, ...words) => mid(partsOf(seconds), ...words);

/** The one large number of a page. `said` is the same for those who hear it. */
export const huge = (figures, said, ...after) => h("p", { class: `huge line ${figures.length > 1 ? "" : "one"}` }, h("span", { class: "vh" }, said),
  h("span", { "aria-hidden": "true" }, figures.map(([n, unit]) => h("span", {}, num(n), unit && h("small", {}, unit))), after));
/** From a hundred hours on, minutes only make it longer. */
export const hugeTime = (seconds, said) => huge(seconds >= 360000 ? partsOf(seconds).slice(0, 1) : partsOf(seconds), said);

/** So that a title is written, and read out, in its own language. */
export const inJapanese = (text) => ({ lang: /[\u3040-\u30ff\u4e00-\u9fff]/.test(text) ? "ja" : undefined });

/** What a title is: from its facts, or else by its activity. */
export const typeOf = ({ type, activity }) => type ?? { "Visual novels": "Visual novel", Games: "Video game" }[activity] ?? activity;

/** The same for ａｂｃ and abc, ō and o, サマー and さまー. */
const plain = (text) => text.normalize("NFKD").replace(/[\u0300-\u036f]/g, "").toLowerCase()
  .replace(/[\u30a1-\u30f6]/g, (letter) => String.fromCharCode(letter.charCodeAt(0) - 0x60));

/** Finds titles by parts of any name they have, in the order they come in. */
export function finder(titles) {
  const all = titles.map((title) => [title, plain([title.title, ...title.other_names, ...title.names.map((name) => name.title)].join("\n"))]);
  return (words) => {
    const wanted = plain(words).split(/\s+/).filter(Boolean);
    return all.filter(([, names]) => wanted.every((word) => names.includes(word))).map(([title]) => title);
  };
}

/* ---------- Entries ---------- */

export const SOURCES = {
  added: "added by hand",
  timer: "from the timer",
  gsm: "from GameSentenceMiner",
  gromit: "from Gromit Reader",
  telly: "from Telly",
  lfg: "from LearnFromGames",
  bsm: "from LearnFromGames Desktop",
  anki: "from Anki",
  auto: "from Tidepool",
  toggl: "from Toggl",
};

/** Deletes at once and offers Undo, which is kinder than asking first. With the
 * keyboard, the focus goes there and back, since the button that had it is gone. */
export const deleteEntry = async (entry, reload) => (await removeEntry(entry, reload))();

/** The same, and gives back what offers Undo, for once the dialog has closed. */
export async function removeEntry(entry, reload) {
  const byKeys = document.activeElement?.matches(":focus-visible");
  await change("DELETE", `/entries/${entry.id}`);
  await reload();
  return () => {
    note(`Deleted ${entry.title || entry.activity}, ${length(entry.seconds)}.`, {
      label: "Undo",
      run: async () => {
        await change("POST", `/entries/${entry.id}/restore`);
        await reload();
        if (byKeys) document.getElementById(`edit-${entry.id}`)?.focus();
      },
    });
    if (byKeys) document.getElementById("note-action").focus();
  };
}

function times({ start, end }) {
  const [from, to] = [clock(start), end ? clock(end) : "now"];
  return from === to ? from : `${from}\u00a0–\u00a0${to}`;
}

/** `of` is the title of the page it is on: the day is what tells its sessions
 * apart there. */
function entryRow(entry, reload, of) {
  const name = `${entry.title || entry.activity}, ${of ? `${dayShort(entry.day)}, ` : ""}${clock(entry.start)}`;
  const what = of ? entry.title !== of && entry.title : entry.title && entry.activity;
  const details = [
    entry.characters > 0 && count(entry.characters, "character", "characters"),
    // Only /days sends it: Today stays short.
    entry.speed && `${num(entry.speed)} an\u00a0hour`,
    entry.cards_mined > 0 && `${count(entry.cards_mined, "card", "cards")} mined`,
    SOURCES[entry.source] ?? entry.source,
    entry.edited && entry.source !== "added" && "edited",
  ].filter(Boolean).join(", ");
  // Anki, from Anki: that is said once.
  const brief = !what && entry.source === "anki" && details === SOURCES.anki;
  // Where two entries overlap, each minute counts once.
  const overlaps = entry.end && entry.seconds - entry.counted >= 60;
  const activity = store.activity(entry.activity_id);
  return h("li", { class: "entry" }, of ? sign(activity ?? {}) : thumb(entry),
    h("span", { class: "what" },
      h("b", of ? {} : inJapanese(entry.title), of ? dayLong(entry.day) : entry.title || entry.activity),
      h("span", { class: "sub" }, `${what ? `${what}, ` : ""}${times(entry)}`),
      !brief && h("span", { class: "sub first-up" }, details),
      overlaps && h("span", { class: "sub" }, `${length(entry.seconds)} long. The rest is counted in another entry.`)),
    h("span", { class: "len" }, length(entry.counted)),
    iconButton(`Edit ${name}`, "pencil", () => editEntry(entry, reload), { class: "quiet", id: `edit-${entry.id}` }),
    iconButton(`Delete ${name}`, "trash", () => deleteEntry(entry, reload).catch((problem) => note(problem.message)), { class: "quiet inline-delete", id: `delete-${entry.id}` }));
}

/** Entries, the newest first. */
export const entryList = (entries, reload) =>
  h("ul", { class: "entries" }, entries.toReversed().map((entry) => entryRow(entry, reload)));

/** The sessions of one title, as the server sends them: the newest first. */
export const sessionList = (entries, title, reload) =>
  h("ul", { class: "entries" }, entries.map((entry) => entryRow(entry, reload, title)));

/* ---------- Milestones ---------- */

export const milestoneName = (milestone) =>
  milestone.key.startsWith("best_week:") ? `Best week: ${span(milestone.key.slice(10), addDays(milestone.key.slice(10), 6))}` : milestone.name;

/** The cover of a finished title with a tick on it, or the sign of any other
 * milestone. */
export function trophy({ cover }, sign = "check") {
  const orb = () => h("span", { class: "orb got" }, icon(sign));
  if (!cover) return orb();
  const picture = h("img", { loading: "lazy", decoding: "async", width: 44, height: 62, alt: "", src: cover.small });
  const box = h("span", { class: "thumb got" }, picture, h("i", {}, icon("check", 14)));
  picture.addEventListener("error", () => box.replaceWith(orb()));
  return box;
}

/** A note above a page about something new. `picture` draws what stands before
 * it, and `tell` says what is new. New ones stay up until the page is left, though
 * the server has been told that they were shown. */
function news({ id, path, one, more, picture, tell }) {
  let shown = [];
  /** Those they have closed: the page can be drawn again from an answer that has them. */
  const closed = new Set();
  const forget = () => (shown = []);
  const banner = (sent) => {
    const fresh = sent.filter(({ key }) => !closed.has(key) && !shown.some((other) => other.key === key));
    shown = [...shown, ...fresh];
    if (fresh.length && document.visibilityState === "visible") {
      // If this fails, they come again at the next visit.
      call("POST", path, { keys: fresh.map(({ key }) => key) }).catch(() => {});
    }
    if (!shown.length) return null;
    const section = h("section", { class: "news", "aria-label": `New ${more}` }, picture(shown),
      h("div", {}, h("h2", {}, shown.length === 1 ? `New ${one}` : `${num(shown.length)} New ${more}`), tell(shown)),
      iconButton(`Close new ${more.toLowerCase()}`, "close", () => {
        for (const { key } of shown) closed.add(key);
        forget();
        section.remove();
      }, { id }));
    return section;
  };
  return [banner, forget];
}

export const [newMilestones, forgetMilestones] = news({
  id: "news-close", path: "/milestones/seen", one: "Milestone", more: "Milestones",
  picture: (shown) => trophy(shown.find((milestone) => milestone.cover) ?? {}, "star"),
  tell: (shown) => h("ul", {}, shown.map((milestone) => h("li", {}, milestoneName(milestone), h("span", { class: "sub" }, `, reached ${dayShort(milestone.day)}`)))),
});
export const [newAchievements, forgetAchievements] = news({
  id: "earned-close", path: "/achievements/seen", one: "Achievement", more: "Achievements",
  picture: (shown) => badge(shown.at(-1), 52),
  tell: (shown) => h("a", { class: "out", id: "see-achievements", href: "/achievements" }, shown.map((one) => one.name).join(", ")),
});
export const forgetNews = () => [forgetMilestones(), forgetAchievements()];
