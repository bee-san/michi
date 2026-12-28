// The recap of each week, on Goals: the last one whole, the others in a list.

import { addDays, button, dayLong, dayShort, get, h, length, monday, num, span, store } from "./kit.js";
import { covers, done, facts, milestoneName } from "./parts.js";

/** The most weeks of one call. */
const AT_ONCE = 60;
/** How many they have asked for. They stay when the page is drawn again. */
let wanted = 9;

export async function readRecaps() {
  const recaps = [];
  let more = true;
  while (more && recaps.length < wanted) {
    const before = recaps.length ? `&before=${recaps.at(-1).from}` : "";
    const answer = await get(`/recaps?most=${Math.min(wanted - recaps.length, AT_ONCE)}${before}`);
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

export function recapPanel({ recaps, more }, reload) {
  if (!recaps.length) return null;
  const [last, ...others] = recaps;
  return h("section", { class: "panel", id: "recap" },
    h("div", { class: "mhead" }, h("h2", {}, last.from === addDays(monday(store.today.day), -7) ? "Last Week" : "Your Week"), h("span", { class: "sub" }, span(last.from, last.to))),
    inside(last),
    others.length > 0 && h("details", { id: "recaps" }, h("summary", {}, "Earlier Weeks"),
      h("ul", { class: "weeks-before" }, others.map(earlier)),
      more && button("Show More Weeks", "add", () => {
        wanted += 24;
        return reload();
      }, { id: "more-weeks", class: "plain" })));
}
