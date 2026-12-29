// The lines they have read, if their text is kept: those of a word, and a search.

import { button, call, count, dayShort, get, h, icon, num, plain, pressing, clock } from "./kit.js";
import { inJapanese } from "./parts.js";
import { look } from "./dialogs.js";

/** How many come at once. */
const PAGE = 20;

/** A line with what was asked for marked. The places count whole characters. */
function marked({ text, marks }) {
  const signs = [...text];
  const parts = [];
  let at = 0;
  for (const [from, length] of marks) {
    if (from < at || !length) continue;
    parts.push(plain(signs.slice(at, from).join("")), h("mark", {}, signs.slice(from, from + length).join("")));
    at = from + length;
  }
  return [...parts, plain(signs.slice(at).join(""))];
}

const line = (found) => h("li", {}, h("p", { class: "theirs", lang: "ja" }, marked(found)),
  h("p", { class: "sub" }, found.title_id
    ? h("a", { class: "theirs", href: `/shelf?title=${found.title_id}`, ...inJapanese(found.title) }, found.title)
    : h("span", { class: "theirs", ...inJapanese(found.title) }, found.title || "Without a Name"),
  h("time", { datetime: found.at }, `${dayShort(found.day)}, ${clock(found.at)}`)));

/** Lines with a button for more of them. `ask(skip)` gives the next ones. */
function pages(first, in_all, id, ask) {
  const list = h("ul", { class: "read-lines", id }, first.map(line));
  const about = h("p", { class: "sub", role: "status" });
  const say = () => { about.textContent = list.children.length < in_all ? `${num(list.children.length)} of ${count(in_all, "line", "lines")}, the newest first.` : in_all > 1 ? `All ${count(in_all, "line", "lines")}, the newest first.` : ""; };
  const more = button("Show More", "add", async () => {
    const had = list.children.length;
    more.disabled = true;
    try {
      const found = await ask(had);
      list.append(...found.map(line));
      say();
      if (!found.length || list.children.length >= in_all) more.remove();
      // The button moves down, or goes: the keys go on with the first new line.
      const next = list.children[had];
      next?.setAttribute("tabindex", "-1");
      next?.focus({ preventScroll: true });
    } catch (problem) {
      about.textContent = problem.message;
    }
    more.disabled = false;
  }, { id: `${id}-more` });
  say();
  return [list, h("div", { class: "lines-end" }, about, first.length < in_all && more)];
}

/** Opens the lines a word is in. */
export async function openWord(id, onproblem) {
  let answer;
  try {
    answer = await get(`/words/${id}/lines?most=${PAGE}`);
  } catch (problem) {
    return onproblem(problem.message);
  }
  const { word, times, times_in_lines, lines, found } = answer;
  const without = times - times_in_lines;
  look({
    title: h("span", { class: "one-word theirs", lang: "ja" }, word),
    wide: true,
    content: [
      h("p", {}, `You have met it ${count(times, "time", "times")}.${lines ? "" : " No line with it is kept."}`,
        lines > 0 && without > 0 && ` ${num(times_in_lines)} of them ${times_in_lines === 1 ? "is" : "are"} in the lines below.`),
      lines > 0 && h("section", { "aria-label": "Lines with it" }, pages(found, lines, "word-lines", async (skip) => (await get(`/words/${id}/lines?most=${PAGE}&skip=${skip}`)).found)),
    ],
  });
}

/** A word that opens its lines, or stays a word if it has none. */
export function wordCell({ id, word, lines }, sub, props = {}, onproblem) {
  const inside = [h("b", { class: "theirs", lang: "ja" }, word), h("span", { class: "sub" }, sub)];
  return h("li", props, lines ? h("button", { type: "button", class: "met", id: `word-${id}`, onclick: pressing(() => openWord(id, onproblem)) }, inside) : inside);
}

/* ---------- The search ---------- */

/** It stays when the page is drawn again, with what was found. It isn't in the
 * address of the page, because it can be a line. */
let panel = null;

function make() {
  const input = h("input", { type: "search", id: "line-search", maxlength: 100, autocomplete: "off", enterkeyhint: "search", lang: "ja", "aria-describedby": "line-search-hint" });
  const found = h("div", { id: "lines-found" });
  const tell = (message) => found.replaceChildren(h("p", { class: "empty", role: "status" }, message));
  let turn = 0;
  const search = async (event) => {
    event.preventDefault();
    const text = input.value.trim();
    if (!text) return tell("Type a word or a part of a line first.");
    const mine = ++turn;
    const ask = (skip) => call("POST", "/lines/search", { search: text, skip, most: PAGE });
    try {
      const answer = await ask(0);
      // An earlier search can come back later.
      if (mine !== turn) return;
      const { words, lines } = answer;
      if (!lines && !words.length) return tell("No kept line has that. Try a shorter part, or the word as it is in a dictionary.");
      found.replaceChildren(...[
        words.length > 0 && h("ul", { class: "to-learn opens", "aria-label": "Words" }, words.map((word) => wordCell(word, `${count(word.times, "time", "times")}, in any form`, {}, tell))),
        ...(lines ? pages(answer.found, lines, "found-lines", async (skip) => (await ask(skip)).found) : [h("p", { class: "empty", role: "status" }, "No kept line has it in just this form. The word above has those with its other forms.")]),
      ].filter(Boolean));
    } catch (problem) {
      if (mine === turn) tell(problem.message);
    }
  };
  return h("section", { class: "panel", id: "find-line" }, h("h2", {}, "Find a Line"),
    h("form", { role: "search", onsubmit: search }, h("div", { class: "field" }, h("label", { for: "line-search" }, "Words in the line"), input),
      h("button", { type: "submit", class: "btn", id: "line-search-go" }, icon("search"), h("span", {}, "Search"))),
    h("p", { class: "sub", id: "line-search-hint" }, "With a space between them, all have to be in it."), found);
}

export function findLine(kept) {
  if (!kept) panel = null;
  else panel ??= make();
  return panel;
}
