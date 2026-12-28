// Charts, for words: how many were new, which titles brought them, how many of
// them are on their cards, and which ones may be worth a card.

import { button, call, count, dayShort, daysBetween, get, h, num, store } from "./kit.js";
import { bar, huge, inJapanese, mid, note, swatch, thumb } from "./parts.js";
import { chart, zoomHelp } from "./chart.js";
import { NOT_YET, PER, labelSteps, rowsOf, unitFor } from "./charts.js";
import { pair } from "./anki.js";
import { findLine, wordCell } from "./lines.js";

/** How many titles and words show before the others are folded away. */
const FEW_TITLES = 6;
const FEW_WORDS = 12;

/* ---------- Reading a file ---------- */

/** The way to add what was read before. */
function past({ keeps_lines }, reload) {
  const file = h("input", { type: "file", class: "vh", tabindex: -1, "aria-hidden": "true", id: "words-file", onchange: async (event) => {
    const [chosen] = event.target.files;
    if (!chosen) return;
    const body = new FormData();
    body.append("file", chosen);
    event.target.value = "";
    const pressed = document.getElementById("words-upload");
    pressed.disabled = true;
    note(`Counting the words in ${chosen.name}. A long history takes a minute…`);
    let text;
    try {
      const told = await call("POST", "/words", body);
      text = told.problems.length ? `${told.note} ${told.problems[0]}` : told.note;
      await reload();
    } catch (problem) {
      text = problem.message;
    }
    const again = document.getElementById("words-upload");
    if (again) again.disabled = false;
    note(text);
  } });
  return h("section", { class: "panel", id: "words-past" }, h("h2", {}, "Read the Past"),
    h("p", {}, "Choose gsm.db from GameSentenceMiner, or lfg.db from a backup of LearnFromGames. Choose it again from time to time to add what you have read since. LearnFromGames can also add words by itself, with “Send the text of lines” switched on there."),
    h("p", { class: "sub" }, `Your time and entries stay as they are. The text of the lines ${keeps_lines ? "is kept" : "isn’t kept"}. `, h("a", { class: "out", href: "/settings#lines" }, keeps_lines ? "Change That in Settings" : "Keep It")),
    h("div", { class: "ways" }, file, button("Choose File", "upload", () => file.click(), { id: "words-upload" })));
}

const nothing = (title, ...text) => h("section", { class: "panel", id: "no-words" }, h("h2", {}, title), h("p", { class: "empty" }, text));

/* ---------- Over time ---------- */

const whole = (answer) => h("section", { class: "panel whole", "aria-label": "New words" }, huge([[answer.new_words]], num(answer.new_words)),
  h("div", { class: "say" },
    h("p", {}, ` new ${answer.new_words === 1 ? "word" : "words"} in ${count(answer.characters, "character", "characters")}${answer.per_10000 === null ? "" : `, ${num(answer.per_10000)} in every 10,000`}.`),
    h("p", { class: "sub" }, "A word is new the first time you read it. Names and numbers aren’t words.")));

const newWords = (answer, shared) => chart({
  ...shared,
  id: "new-words",
  title: `New Words per ${PER[answer.by]}`,
  value: (row) => (row.future ? null : row.new_words),
  axis: num,
  tell: (row) => row.future ? NOT_YET : [["", count(row.new_words, "new word", "new words")], ...(row.characters ? [["Characters", num(row.characters)]] : [])],
  columns: [[shared.column, (row) => row.name], ["New Words", (row) => num(row.new_words)], ["Characters", (row) => num(row.characters)]],
  empty: "No new words in this period.",
});

const density = (answer, shared) => chart({
  ...shared,
  id: "word-density",
  title: "New Words per 10,000 Characters",
  line: true,
  value: (row) => (row.future ? null : row.per_10000),
  axis: num,
  tell: (row) => row.future ? NOT_YET : [["", row.per_10000 === null ? (row.characters ? "too little reading to say" : "nothing read there") : `${num(row.per_10000)} in 10,000 characters`]],
  columns: [[shared.column, (row) => row.name], ["In 10,000 Characters", (row) => (row.per_10000 === null ? "–" : num(row.per_10000))]],
  empty: "Too little was read in this period to say.",
});

/* ---------- Titles ---------- */

function byTitle({ titles, titles_in_all }) {
  if (!titles.length) return null;
  const row = (title) => {
    const inside = [thumb(title), h("span", { class: "what" }, h("b", { class: "theirs", ...inJapanese(title.title) }, title.title || "Without a Name"),
      title.per_10000 !== null && h("span", { class: "sub" }, `${num(title.per_10000)} in 10,000 characters`)), h("span", { class: "len" }, count(title.new_words, "word", "words"))];
    return h("li", {}, title.title_id ? h("a", { class: "share", href: `/shelf?title=${title.title_id}` }, inside) : h("div", { class: "share" }, inside));
  };
  const list = (titles) => h("ul", { class: "shares of-cards" }, titles.map(row));
  return h("section", { class: "panel", id: "word-titles" }, h("h2", {}, "Titles with the Most New Words"),
    h("p", { class: "sub" }, "Each word is with the title you met it in first."),
    list(titles.slice(0, FEW_TITLES)),
    titles.length > FEW_TITLES && h("details", { id: "word-titles-more" }, h("summary", {}, `${num(titles.length - FEW_TITLES)} More`), list(titles.slice(FEW_TITLES)),
      titles_in_all > titles.length && h("p", { class: "sub" }, `These are the first ${num(titles.length)} of ${num(titles_in_all)}.`)));
}

/* ---------- Next to Anki ---------- */

function onCards({ met }) {
  if (!met) return null;
  const { known, on_cards } = met.of_100;
  const part = (name, slot, n, words, sub) => h("li", {}, h("div", { class: "share" }, swatch(slot),
    h("span", { class: "what" }, h("b", {}, name), h("span", { class: "sub" }, `${count(words, "different word", "different words")}${sub}`), bar(n / 100, `${name}: ${n} of 100`, `c${slot}`)),
    h("span", { class: "len" }, num(n))));
  return h("section", { class: "panel", id: "word-cards" }, h("h2", {}, "Words You Know From Anki"),
    mid([[known]], h("span", {}, "of 100 words you meet are on a card you know")),
    h("p", { class: "sub" }, "Of everything you have read so far."),
    h("ul", { class: "shares keys alone" },
      part("Known", 0, known, met.known, ""),
      part("On a Card", 2, on_cards - known, met.on_cards - met.known, ", not known yet"),
      part("On No Card", 7, 100 - on_cards, met.words - met.on_cards, ". You may well know them anyway")));
}

function worthLearning({ met, to_learn, to_learn_in_all }) {
  if (!met || !to_learn.length) return null;
  const opens = to_learn.some((word) => word.lines);
  const word = (word) => wordCell(word, `${num(word.times)} times in ${count(word.titles.length, "title", "titles")}`, { title: word.titles.join(", ") }, note);
  const list = (words) => h("ul", { class: `to-learn ${opens ? "opens" : ""}` }, words.map(word));
  const more = to_learn.slice(FEW_WORDS);
  return h("section", { class: "panel", id: "to-learn" }, h("h2", {}, "Words Worth a Card"),
    h("p", { class: "sub" }, "You have met them 5 times or more, in several titles. Some can be names.", opens && " Press one to see its lines."),
    list(to_learn.slice(0, FEW_WORDS)),
    more.length > 0 && h("details", { id: "to-learn-more" }, h("summary", {}, `${num(more.length)} More`), list(more),
      to_learn_in_all > to_learn.length && h("p", { class: "sub" }, `These are the first ${num(to_learn.length)} of ${num(to_learn_in_all)}.`)));
}

export async function wordCharts(from, to, zoom, unzoom, { reload }) {
  const today = store.today.day;
  let answer = null;
  if (!from) {
    // Words can go back further than the log, if a file did.
    answer = await get(`/stats/words?by=month&from=${today}&to=${today}`);
    from = [answer.first_day, store.today.first_day, today].filter(Boolean).sort()[0];
  }
  const covered = daysBetween(from, to) + 1;
  const by = unitFor(covered);
  answer = await get(`/stats/words?by=${by}&from=${from}&to=${to}`);
  if (!answer.counting && !answer.first_day) {
    return [nothing("No Dictionary Yet", "Install it on the server first. The page about running Michi says how.")];
  }
  const more = answer.counting && past(answer, reload);
  if (!answer.first_day) {
    return [nothing("No Words Yet", "To begin with what you have read already, choose its file below."), more];
  }
  const rows = rowsOf(answer.rows, by, covered);
  const shared = { rows, now: (row) => by === "day" && row.from === today, steps: labelSteps(by, covered), column: PER[by], zoom, unzoom };
  const some = answer.characters > 0;
  return [
    some ? whole(answer) : nothing("No Words in This Period", `Your words are from ${dayShort(answer.first_day)}${answer.last_day > answer.first_day ? ` to ${dayShort(answer.last_day)}` : ""}.`),
    some && covered > 1 && [pair(newWords(answer, shared), density(answer, shared)), zoomHelp()],
    byTitle(answer),
    pair(onCards(answer), worthLearning(answer)),
    findLine(answer.lines_kept),
    more,
  ];
}
