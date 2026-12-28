// The last months on Today, a square for each day and a column for each week.
// Twelve months on a PC, six on a phone. They are read with the pointer, a
// finger, the keys or the arrows.

import { addDays, addMonths, count, dayLong, h, length, minutes, monthEnd, monthShort, monthStart, num, store } from "./kit.js";
import { atGoal, pager } from "./parts.js";
import { inWords, say, shadeIn, shades, squares, weeksOf } from "./squares.js";

const months = () => (matchMedia("(max-width: 699px)").matches ? 6 : 12);

/** The first and the last day it shows, up to a day. */
export const yearDays = (until) => [monthStart(addMonths(until, 1 - months())), until];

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
  const turn = (day) => async () => {
    await go({ until: day });
    say(document.getElementById("year-head").textContent);
  };
  const later = monthEnd(addMonths(until, months()));
  return h("section", { class: "months", id: "year", "aria-labelledby": "year-head" },
    h("div", { class: "mhead" }, h("h2", { id: "year-head" }, now ? `The Last ${months()} Months` : `${monthShort(rows[0].from)} ${rows[0].from.slice(0, 4)} – ${monthShort(until)} ${until.slice(0, 4)}`),
      pager(`${months()} months`, ["Earlier months", turn(addDays(rows[0].from, -1)), { id: "earlier", disabled: rows[0].from <= (store.today.first_day ?? today) }], ["Later months", turn(later >= today ? null : later), { id: "later", disabled: now }])),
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
