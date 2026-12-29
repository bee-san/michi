// The recap of each week, on Goals: the last one whole, the others in a list.

import { recaps as asked } from "./asks.js";
import { addDays, button, dayLong, dayShort, get, h, length, monday, num, span, store } from "./kit.js";
import { covers, done, facts, milestoneName, note } from "./parts.js";

/** How many more weeks one press shows. */
const MORE = 24;

/** The next ones before a week, as many as are asked for at once. */
const before = (from) => get(`/recaps?most=${MORE}&before=${from}`);

export async function readRecaps() {
  const recaps = [];
  let more = true;
  while (more && recaps.length < asked.wanted) {
    const before = recaps.length ? `&before=${recaps.at(-1).from}` : "";
    const answer = await get(`/recaps?most=${Math.min(asked.wanted - recaps.length, asked.atOnce)}${before}`);
    recaps.push(...answer.recaps);
    ({ more } = answer);
  }
  return { recaps, more };
}

/** A quiet week has a sentence and what there was, and no numbers next to it. */
function inside({ text, better, quiet, best_day: best, cards, characters, milestones, titles }) {
  const numbers = quiet ? [] : [
    best && ["Best day", length(best.seconds), dayLong(best.day)],
    cards > 0 && ["Cards", num(cards)],
    characters > 0 && ["Characters", num(characters)],
  ].filter(Boolean);
  return h("div", { class: "recap" },
    h("p", { class: "say" }, text),
    better && done(better.text),
    numbers.length > 0 && facts(...numbers),
    milestones.length > 0 && h("ul", { class: "firsts" }, milestones.map((milestone) =>
      h("li", {}, h("b", {}, milestoneName(milestone)), h("span", { class: "sub" }, dayShort(milestone.day))))),
    titles.length > 0 && covers(titles));
}

const earlier = (recap) => h("li", {}, h("details", { id: `recap-${recap.from}` },
  h("summary", {}, h("span", { class: "week-name" }, span(recap.from, recap.to)), h("span", { class: "sub" }, recap.quiet ? "a quiet week" : length(recap.seconds))),
  inside(recap)));

export function recapPanel({ recaps, more }) {
  if (!recaps.length) return null;
  const [last, ...others] = recaps;
  const list = h("ul", { class: "weeks-before" }, others.map(earlier));
  let { from } = recaps.at(-1);
  // They come below the ones that are here. The page stays as it is.
  const add = async (event) => {
    const pressed = event.currentTarget;
    try {
      const answer = await before(from);
      asked.wanted += MORE;
      list.append(...answer.recaps.map(earlier));
      from = answer.recaps.at(-1)?.from ?? from;
      if (!answer.more) pressed.remove();
    } catch (problem) {
      note(problem.message);
    }
  };
  return h("section", { class: "panel", id: "recap" },
    h("div", { class: "mhead" }, h("h2", {}, last.from === addDays(monday(store.today.day), -7) ? "Last Week" : "Your Week"), h("span", { class: "sub" }, span(last.from, last.to))),
    inside(last),
    others.length > 0 && h("details", { id: "recaps" }, h("summary", {}, "Earlier Weeks"),
      list,
      more && button("Show More Weeks", "add", add, { id: "more-weeks", class: "plain" })));
}
