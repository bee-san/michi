// Charts, for kanji: how many of the jōyō kanji they know, every kanji by how
// well they know it, and those they have read that are on no card.

import { changed, unitFor } from "./asks.js";
import { choices, count, dayShort, daysBetween, get, h, icon, num, plain, pressing, signed, store } from "./kit.js";
import { huge, inJapanese, note } from "./parts.js";
import { look } from "./dialogs.js";
import { chart, zoomHelp } from "./chart.js";
import { NOT_YET, PER, labelSteps, rowsOf } from "./charts.js";

/** From the best to none: the name in the API, its class, and what it is called. */
const LEVELS = [
  ["well_known", "k4", "Known Well"],
  ["known", "k3", "Known"],
  ["studied", "k2", "Studied"],
  ["new", "k1", "Not Studied Yet"],
  ["not_in_anki", "k0", "Not in Anki"],
];
const nameOf = (level) => LEVELS.find(([key]) => key === level)[2];

const BY = [["grade", "School Grade"], ["jlpt", "JLPT"], ["common", "How Common"]];

/** How many words and kanji show before the others are folded away. */
const FEW_WORDS = 12;
const FEW_READ = 18;

const onPhone = matchMedia("(max-width: 699px)");

/* ---------- One kanji ---------- */

const swatch = (level) => h("i", { class: `kan ${LEVELS.find(([key]) => key === level)[1]}`, "aria-hidden": "true" });

function since({ level, known_since, first_known }) {
  if (known_since) return `Known since ${dayShort(known_since)}${first_known < known_since ? `, and for the first time on ${dayShort(first_known)}` : ""}.`;
  if (first_known) return `Known for the first time on ${dayShort(first_known)}.`;
  return { studied: "You are learning it.", new: "It is on a card you haven’t studied yet.", not_in_anki: "It is on none of your cards." }[level] ?? "";
}

function wordList(words) {
  const list = (words) => h("ul", { class: "to-learn" }, words.map(({ word, level }) => h("li", {}, h("b", { lang: "ja" }, word), h("span", { class: "sub level" }, swatch(level), nameOf(level)))));
  const more = words.slice(FEW_WORDS);
  return [list(words.slice(0, FEW_WORDS)), more.length > 0 && h("details", {}, h("summary", {}, `${num(more.length)} More`), list(more))];
}

/** Goes up with each kanji they open. */
let opening = 0;
async function open(kanji) {
  const mine = ++opening;
  let answer;
  try {
    answer = await get(`/kanji/${encodeURIComponent(kanji)}`);
  } catch (problem) {
    return note(problem.message);
  }
  // They pressed another one meanwhile, or this one twice.
  if (mine !== opening) return;
  const { words, words_in_all, read } = answer;
  const lists = [answer.grade && (answer.grade.startsWith("Grade") ? `School ${answer.grade.toLowerCase()}` : answer.grade), answer.jlpt && `JLPT ${answer.jlpt}`, answer.common && `number ${num(answer.common)} by how common it is`].filter(Boolean).join(", ");
  look({
    title: h("span", { class: "one-kanji", lang: "ja" }, plain(kanji)),
    wide: true,
    content: [
      h("div", { class: "of-kanji" },
        h("p", { class: "level" }, swatch(answer.level), h("b", {}, nameOf(answer.level))),
        h("p", {}, since(answer)),
        h("p", { class: "sub" }, lists ? `${lists[0].toUpperCase()}${lists.slice(1)}.` : "On none of the lists.")),
      words.length > 0 && h("section", {}, h("h3", {}, count(words_in_all, "Word With It", "Words With It")), wordList(words),
        words_in_all > words.length && h("p", { class: "sub" }, `These are the ${num(words.length)} you know best.`)),
      read && h("section", {}, h("h3", {}, `Read ${count(read.times, "Time", "Times")}`),
        h("p", { class: "sub" }, `${read.first_day === read.last_day ? `On ${dayShort(read.first_day)}` : `From ${dayShort(read.first_day)} to ${dayShort(read.last_day)}`}.`),
        h("ul", { class: "read-in" }, read.titles.slice(0, 5).map((title) => h("li", {}, h("span", { class: "theirs", ...inJapanese(title.title) }, title.title || "Without a Name"), h("b", {}, num(title.times))))),
        read.titles.length > 5 && h("p", { class: "sub" }, `And ${count(read.titles.length - 5, "more title", "more titles")}.`)),
    ],
  });
}

/* ---------- The number, and over time ---------- */

/** What the page is about, at the end of the period. */
function whole({ joyo, known }, rows, to, covered) {
  const past = rows.filter((row) => !row.future && row.joyo !== null);
  const over = to < store.today.day;
  if (over && !past.length) return h("section", { class: "panel" }, h("h2", {}, "No Kanji Known Yet"), h("p", { class: "empty" }, "Choose a later period."));
  // What Anki said last is also right on a day without reviews.
  const now = over ? past.at(-1).joyo : joyo.known;
  const others = over ? past.at(-1).known - now : known - now;
  const change = covered > 1 && past.length > 1 && `, ${signed(now - past[0].joyo)} since ${dayShort(past[0].to)}`;
  return h("section", { class: "panel whole", "aria-label": "Kanji you know" }, huge([[now]], num(now)),
    h("div", { class: "say" },
      h("p", {}, ` of the ${num(joyo.kanji)} jōyō kanji known${over ? ` at the end of ${dayShort(to)}` : ""}${change || ""}.${others > 0 ? ` And ${num(others)} that ${others === 1 ? "isn’t" : "aren’t"} jōyō.` : ""}`),
      h("p", { class: "sub" }, "A kanji is known if you know a card whose word has it. The jōyō kanji are those taught at school in Japan.")));
}

const overTime = (answer, shared) => chart({
  ...shared,
  id: "kanji-known",
  line: true,
  title: "Jōyō Kanji You Know",
  value: (row) => (row.future ? null : row.joyo),
  axis: num,
  event: (row) => row.cards_reset,
  eventName: "Cards reset",
  tell: (row) => row.future ? NOT_YET : [["", row.joyo === null ? "no reviews yet" : `${num(row.joyo)} of ${num(answer.joyo_in_all)}`], ...(row.joyo === null ? [] : [["All kanji", num(row.known)]])],
  columns: [[shared.column, (row) => row.name], ["Jōyō Kanji", (row) => num(row.joyo)], ["All Kanji", (row) => num(row.known)], ["Change", (row, before) => (before?.joyo == null ? "–" : signed(row.joyo - before.joyo))]],
  empty: "No kanji known in this period.",
});

/* ---------- Every kanji ---------- */

const EDRDG = [["KANJIDIC2", "https://www.edrdg.org/wiki/index.php/KANJIDIC_Project"], ["CC BY-SA 4.0", "https://creativecommons.org/licenses/by-sa/4.0/"]];
const CREDITS = {
  grade: ["The grades are from KANJIDIC2, by the Electronic Dictionary Research and Development Group.", ...EDRDG],
  common: ["By how often a kanji stood in newspapers. From KANJIDIC2, by the Electronic Dictionary Research and Development Group.", ...EDRDG],
  // The site itself is gone.
  jlpt: ["There has been no official list since 2010. This one is by Jonathan Waller (tanos.co.uk), under Creative Commons BY.",
    ["JLPT Resources", "https://web.archive.org/web/2020/http://www.tanos.co.uk/jlpt/"], ["Its Terms", "https://web.archive.org/web/2020/http://www.tanos.co.uk/jlpt/sharing/"]],
};

/** The groups they have opened or folded, so that they stay so. */
const folded = new Map();
/** The kanji the keys are on, in each group. */
const kept = new Map();

/** The kanji of a group. It is one control: the arrows move in it, and Enter or
 * a click opens one. */
function wall(group) {
  const all = [...group.all];
  const levelOf = new Map(LEVELS.flatMap(([key, name, words]) => [...group.levels[key]].map((kanji) => [kanji, [name, words]])));
  const id = `wall-${group.key}`;
  const cells = all.map((kanji, i) => {
    const [name, words] = levelOf.get(kanji);
    return h("span", { class: `kan ${name}`, role: "option", id: `${id}-${i}`, "aria-label": `${kanji}, ${words.toLowerCase()}`, "aria-selected": "false" }, plain(kanji));
  });
  let at = Math.min(kept.get(id) ?? 0, all.length - 1);
  const move = (to, shown = true) => {
    cells[at].setAttribute("aria-selected", "false");
    at = Math.max(0, Math.min(all.length - 1, to));
    kept.set(id, at);
    cells[at].setAttribute("aria-selected", "true");
    list.setAttribute("aria-activedescendant", cells[at].id);
    if (shown) cells[at].scrollIntoView({ block: "nearest" });
  };
  /** How many stand in a row, which the width of the page decides. */
  const across = () => Math.max(1, cells.findIndex((cell) => cell.offsetTop > cells[0].offsetTop));
  const list = h("div", {
    class: "wall-of", id, role: "listbox", tabindex: 0, lang: "ja", "aria-label": `Kanji of ${group.name}`,
    onclick: (event) => {
      const to = cells.indexOf(event.target.closest(".kan"));
      if (to < 0) return;
      move(to, false);
      open(all[to]);
    },
    onkeydown: (event) => {
      if (event.ctrlKey || event.metaKey || event.altKey) return;
      const row = event.key.startsWith("Page") ? across() * 5 : across();
      const to = { ArrowLeft: at - 1, ArrowRight: at + 1, ArrowUp: at - row, ArrowDown: at + row, PageUp: at - row, PageDown: at + row, Home: 0, End: all.length - 1 }[event.key];
      if (event.key === "Enter" || event.key === " ") open(all[at]);
      // Up from the first row stays where it is, and doesn't jump to its start.
      else if (to !== undefined) (to >= 0 && to < all.length) || !event.key.endsWith("p") ? move(to) : null;
      else return;
      event.preventDefault();
    },
  }, cells);
  move(at, false);
  return list;
}

const share = (group) => h("span", { class: "parts-of", "aria-hidden": "true" }, LEVELS.slice(0, 3).map(([key, name]) => {
  const n = [...group.levels[key]].length;
  return n > 0 && h("i", { class: name, style: { "flex-grow": String(n) } });
}), h("i", { class: "left", style: { "flex-grow": String([...group.levels.new, ...group.levels.not_in_anki].length) } }));

const grouped = (by) => ({ by: by === "grade" ? null : by });

function grid(answer, { go }) {
  const { groups, by } = answer;
  // On a phone only the first group with something left to learn is open.
  const next = groups.find((group) => group.known < group.kanji) ?? groups[0];
  const part = (group) => {
    const id = `group-${group.key}`;
    const details = h("details", { id, class: "kanji-group", open: folded.get(id) ?? (!onPhone.matches || group === next) },
      h("summary", { id: `${id}-name` }, h("span", { class: "what" }, h("span", { class: "names" }, h("b", {}, group.name), h("span", { class: "sub" }, `${num(group.known)} of ${num(group.kanji)} known`)), share(group))));
    // The kanji come when they are to be seen: there are more than two thousand.
    const fill = () => details.open && !details.querySelector(".wall-of") && details.append(wall(group));
    fill();
    details.addEventListener("toggle", () => {
      folded.set(id, details.open);
      fill();
    });
    return details;
  };
  const total = (key) => groups.reduce((sum, group) => sum + [...group.levels[key]].length, 0);
  return h("section", { class: "panel", id: "kanji" },
    h("div", { class: "chart-head" }, h("div", {}, h("h2", {}, "Every Kanji"), h("p", { class: "sub" }, "Press one to see your words with it. Known well means that its card comes back after 3 weeks or more.")),
      choices("by", "Group by", BY, by, (value) => go(grouped(value)), (value) => changed(grouped(value)))),
    h("ul", { class: "shades kanji-key" }, LEVELS.filter(([key]) => total(key) > 0).map(([key, , name]) => h("li", {}, swatch(key), name, " ", h("b", {}, num(total(key)))))),
    groups.map(part),
    h("div", { class: "credit" }, h("p", { class: "sub" }, CREDITS[by][0]),
      h("ul", { class: "links", "aria-label": "Where the list is from" }, CREDITS[by].slice(1).map(([name, url]) => h("li", {}, h("a", { class: "out", href: url, target: "_blank", rel: "noreferrer" }, name))))));
}

/* ---------- Read, but not in Anki ---------- */

function missing({ read, in_anki }) {
  const { first_day, not_in_anki, not_in_anki_in_all } = read;
  const panel = (...inside) => h("section", { class: "panel", id: "kanji-read" }, h("h2", {}, "Read, but Not in Anki Yet"), inside);
  if (!first_day) {
    return panel(h("p", { class: "empty" }, "To see them, choose the file of GameSentenceMiner or LearnFromGames."),
      h("p", {}, h("a", { class: "out", href: "/charts?show=words" }, "Read the Past")));
  }
  if (!in_anki) return null;
  if (!not_in_anki.length) return panel(h("p", {}, `Every kanji you have read 3 times or more since ${dayShort(first_day)} is on a card.`));
  const cell = ({ kanji, times, titles }) => h("li", {}, h("button", { type: "button", class: "met", id: `met-${kanji}`, title: titles.join(", "), onclick: pressing(() => open(kanji)) },
    h("span", { class: "sign-of", lang: "ja" }, plain(kanji)), h("span", { class: "sub" }, `${count(times, "time", "times")} in ${count(titles.length, "title", "titles")}`)));
  const list = (some) => h("ul", { class: "met-list" }, some.map(cell));
  const more = not_in_anki.slice(FEW_READ);
  return panel(h("p", { class: "sub" }, `You have read them 3 times or more since ${dayShort(first_day)}.`), list(not_in_anki.slice(0, FEW_READ)),
    more.length > 0 && h("details", { id: "kanji-read-more" }, h("summary", {}, `${num(more.length)} More`), list(more),
      not_in_anki_in_all > not_in_anki.length && h("p", { class: "sub" }, `These are the first ${num(not_in_anki.length)} of ${num(not_in_anki_in_all)}.`)));
}

export async function kanjiCharts(from, to, zoom, unzoom, context, asked) {
  const today = store.today.day;
  const covered = daysBetween(from, to) + 1;
  const unit = unitFor(covered);
  const [all, time] = await Promise.all([get(asked.all), get(asked.time)]);
  if (!all.in_anki) {
    return [h("section", { class: "panel", id: "no-kanji" }, h("h2", {}, "No Kanji Yet"), h("p", { class: "empty" }, "They are here within 15 minutes after Anki syncs."),
      h("p", {}, h("a", { class: "btn", href: "/settings" }, "Choose the Field With the Word", icon("right")))), all.read.first_day && missing(all)];
  }
  const rows = rowsOf(time.rows, unit, covered);
  const shared = { rows, now: (row) => unit === "day" && row.from === today, steps: labelSteps(unit, covered), column: PER[unit], zoom, unzoom };
  const some = rows.some((row) => !row.future && row.joyo !== null);
  return [whole(all, rows, to, covered), covered > 1 && some && [overTime(time, shared), zoomHelp()], grid(all, context), missing(all)];
}
