// The last months on Today, a square for each day and a column for each week.
// Twelve months on a PC, six on a phone. They are read with the pointer, a
// finger, the keys or the arrows.

import { changed, months, untilOf, yearDays } from "./asks.js";
import { addDays, addMonths, count, dayLong, h, length, minutes, monthEnd, monthShort, num, store } from "./kit.js";
import { atGoal, pager } from "./parts.js";
import { inWords, say, shadeIn, shades, squares, weeksOf } from "./squares.js";

export { yearDays } from "./asks.js";

const says = (row) => `${dayLong(row.from)}: ${row.seconds ? length(row.seconds) : row.from === store.today.day ? "nothing yet" : "a day off"}${atGoal(row) ? `, goal of ${minutes(row.target)} reached` : ""}`;
/** Where the shades begin, in seconds, while there is no time to work it out from. */
const FIRST = [600, 1200, 2400];

/** How regular they are. */
export function regular(streak) {
  const goals = streak.goal_days_last_30;
  const figure = (number, text) => h("p", {}, h("b", {}, num(number)), ` ${text}`);
  return h("div", { class: "regular" },
    // On days before there was a goal, none could be reached.
    goals.set ? figure(goals.reached, goals.set < 30 ? `of ${count(goals.set, "day", "days")} with a goal reached it` : "of the last 30 days at goal")
      : figure(streak.at_goal_last_30, "of the last 30 days with Japanese"),
    streak.days > 0 && figure(streak.days, streak.days === 1 ? "day in a row" : "days in a row"),
    figure(streak.longest, `${streak.longest === 1 ? "day" : "days"} is the longest streak`));
}

export function year(rows, { go, until }) {
  const today = store.today.day;
  // From the whole log, as on Charts, so that a shade means the same on both.
  const steps = store.today.steps ?? FIRST;
  const now = until >= today;
  /** The last day of the months before or after those until `until`. */
  const earlier = (until) => addDays(yearDays(until)[0], -1);
  const after = (until) => {
    const day = monthEnd(addMonths(until, months()));
    return day >= today ? null : day;
  };
  // From the months they turned to last, which may not be drawn yet.
  const turn = (to) => async () => {
    const from = untilOf(new URLSearchParams(location.search), store.today);
    if (to === earlier && yearDays(from)[0] <= (store.today.first_day ?? today)) return;
    await go({ until: to(from) });
    say(document.getElementById("year-head").textContent);
  };
  return h("section", { class: "months", id: "year", "aria-labelledby": "year-head" },
    h("div", { class: "mhead" }, h("h2", { id: "year-head" }, now ? `The Last ${months()} Months` : `${monthShort(rows[0].from)} ${rows[0].from.slice(0, 4)} – ${monthShort(until)} ${until.slice(0, 4)}`),
      pager(`${months()} months`, ["Earlier months", turn(earlier), { id: "earlier", "data-turns": true, "data-to": changed({ until: earlier(until) }), disabled: rows[0].from <= (store.today.first_day ?? today) }], ["Later months", turn(after), { id: "later", "data-turns": true, "data-to": changed({ until: after(until) }), disabled: now }])),
    squares({
      id: "days", name: "Time on each day", rows, key: (row) => row.from, blocks: [weeksOf(rows, { dayOf: (row) => row.from, monthOf: monthShort })],
      help: "Each square is a day, and a stronger colour is more time. Point at a day, tap it, or use the arrow keys, to read it.",
      shade: (row) => shadeIn(steps)(row.seconds), dotted: atGoal, says,
      // It opens on today, or on the last day with some time while today has none.
      start: rows.at(-1).from === today && rows.some((row) => row.seconds) ? rows.findLastIndex((row) => row.seconds) : rows.length - 1,
      unit: ["Day", "Previous day", "Next day"], ids: { before: "day-before", after: "day-after", open: "open-day" },
      link: (row) => [`/history?day=${row.from}`, `Open Day: ${dayLong(row.from)}`], opens: "Open Day",
      legend: shades(inWords(steps, (seconds) => minutes(seconds / 60)), rows.some(atGoal) && "goal reached"),
    }));
}
