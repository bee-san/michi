// History: a month whose days fill up with the covers of what they read, and next
// to it the day they chose. Below are its week, its month, and what they went into.

import { asks, changed, historyOf } from "./asks.js";
import { addDays, addMonths, button, count, dayLong, dayNumber, dayShort, daysBetween, get, h, icon, length, minutes, monday, monthName, monthStart, num, pressing, span, store } from "./kit.js";
import { atGoal, covers, dayBar, done, entryList, facts, hugeTime, longestOf, midTime, pager, shareOf } from "./parts.js";
import { addTime } from "./dialogs.js";

const WEEKDAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/** The title a day had most of, if it had one. */
function mainOf(row, titles) {
  const most = Math.max(...row.titles);
  return most > 0 ? titles[row.titles.indexOf(most)] : null;
}

/** A day fills up from below: with the cover of what it had most of, or else
 * with Michi's green. */
function tile(row, title, longest) {
  const share = row.seconds ? Math.max(shareOf(row, longest), 0.06) : 0;
  const level = { "--f": `${Math.round(share * 100)}%` };
  const plain = () => h("i", { class: "level", style: level });
  const place = h("span", { class: `tile ${row.seconds ? "" : "off"}` });
  if (share && title?.cover) {
    const picture = h("img", { loading: "lazy", decoding: "async", width: 60, height: 80, alt: "", src: title.cover.small });
    const veil = h("i", { class: "veil", style: level });
    picture.addEventListener("error", () => {
      picture.replaceWith(plain());
      veil.remove();
    });
    place.append(picture, veil);
  } else if (share) place.append(plain());
  if (atGoal(row)) place.append(h("i", { class: "tick" }, icon("check", 12)));
  return place;
}

function calendar(first, { rows, titles }, chosen, stop, choose) {
  const today = store.today.day;
  const longest = longestOf(rows);
  return [
    h("div", { class: "dow", "aria-hidden": "true" }, WEEKDAYS.map((name) => h("span", {}, name))),
    h("div", { class: "cal", id: "days", role: "group", "aria-label": "Days. Use the arrow keys to move, and Enter to open one.", onkeydown: walk },
      Array.from({ length: daysBetween(monday(first), first) }, () => h("span")), rows.map((row) => {
        const day = row.from;
        const number = h("span", { class: "number" }, dayNumber(day));
        if (day > today) return h("span", { class: "day future" }, h("span", { class: "tile" }), number);
        const title = mainOf(row, titles);
        const says = `${dayLong(day)}: ${row.seconds ? length(row.seconds) : day === today ? "nothing yet" : row.rest_days ? "a rest day" : "a day off"}${title ? `, most of it ${title.title}` : ""}${atGoal(row) ? ", goal reached" : ""}`;
        return h("button", { type: "button", class: `day ${day === today ? "now" : ""}`, id: `day-${day}`, "data-day": day, "data-to": changed({ day, month: first.slice(0, 7) }), "aria-label": says, title: says, "aria-pressed": String(day === chosen), tabindex: day === stop ? 0 : -1, onclick: pressing(() => choose(day)) },
          tile(row, title, longest), number);
      })),
  ];
}

/** The arrow keys walk through the days, which are one stop for Tab. */
function walk(event) {
  const step = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 }[event.key];
  const from = event.target.dataset?.day;
  if (!step || !from) return;
  const to = document.getElementById(`day-${addDays(from, step)}`);
  if (!to) return;
  event.preventDefault();
  event.target.tabIndex = -1;
  to.tabIndex = 0;
  to.focus();
}

/** What the picture of the month means, with only what is on it. */
function legend(rows, titles) {
  if (!rows.some((row) => row.seconds)) return "Each day fills up with the time it had.";
  const goals = rows.some((row) => row.target);
  const level = goals ? "Each day fills up to the goal it had" : "Each day is as full as its time, next to the longest day here";
  return `${level}${titles.some((title) => title.cover) ? ", with the cover of what it had most of" : ""}.${rows.some(atGoal) ? " A tick is a day at goal." : ""}`;
}

/** The day and the month they turned to last, which may not be drawn yet. */
const at = () => historyOf(new URLSearchParams(location.search), store.today);
const earliest = (...days) => days.sort()[0];

function oneDay(day, answer, { go, reload }) {
  const { goal, seconds, activities } = answer;
  const today = store.today.day;
  const turn = (by) => () => go({ day: earliest(addDays(at().day, by), today), month: null });
  const line = goal?.reached ? done(`Goal of ${minutes(goal.target)} reached`)
    : seconds > 0 && goal && h("p", { class: "say" }, `The goal was ${minutes(goal.target)}.`);
  const numbers = [answer.cards > 0 && ["Cards reviewed", num(answer.cards)], answer.characters > 0 && ["Characters read", num(answer.characters)], answer.cards_mined > 0 && ["Cards mined", num(answer.cards_mined)],
    ...answer.speed.map((kind) => ["Characters an hour", num(kind.speed), kind.activity])].filter(Boolean);
  return h("section", { class: "panel one-day", id: "one-day" },
    h("div", { class: "mhead" }, h("h2", {}, dayLong(day)), pager("Day",
      ["Day before", turn(-1), { id: "day-before", "data-turns": true, "data-to": changed({ day: addDays(day, -1), month: null }) }],
      ["Day after", turn(1), { id: "day-after", "data-turns": true, "data-to": changed({ day: addDays(day, 1), month: null }), disabled: day >= today }])),
    // A large 0 would say no more than this.
    seconds > 0 ? hugeTime(seconds, length(seconds)) : h("p", { class: "figure small" }, day === today ? "Nothing yet" : answer.rest ? "A rest day" : "A day off"), line,
    activities.length > 0 && dayBar({ activities, seconds, goal }),
    numbers.length > 0 && facts(...numbers),
    h("div", { class: "mhead" }, h("h3", {}, "Entries"), day < today && button("Add", "add", () => addTime(reload, day), { id: "add-here", "aria-label": `Add time on ${dayLong(day)}` })),
    answer.entries.length ? entryList(answer.entries, reload)
      : h("p", { class: "empty" }, day === today ? "Start a timer, or add time." : "Add time to fill it in."));
}

function summary(kind, sum) {
  const going = sum.previous.seconds_at_same_point !== null;
  const before = going ? sum.previous.seconds_at_same_point : sum.previous.seconds;
  return h("section", { class: "panel sum", id: kind }, h("h2", {}, kind === "week" ? "Week " : "Month ", h("span", { class: "sub" }, kind === "week" ? span(sum.from, sum.to) : monthName(sum.from))),
    midTime(sum.seconds), before > 0 && h("p", { class: "sub" }, `The ${kind} before had ${length(before)}${going ? " at this point" : ""}.`),
    facts(
      ["Average a day", length(sum.average.seconds)],
      sum.goal_days.set ? ["Days at goal", `${num(sum.goal_days.reached)} of ${num(sum.goal_days.set)}`] : ["Days with Japanese", `${num(sum.days_with_time)} of ${num(sum.days)}`],
      sum.cards > 0 && ["Cards", num(sum.cards)],
      sum.characters > 0 && ["Characters", num(sum.characters)],
      sum.best_day && ["Best day", length(sum.best_day.seconds), dayShort(sum.best_day.day)]));
}

export async function view(context) {
  const { params, go } = context;
  const today = store.today.day;
  const { day, first } = historyOf(params, store.today);
  const [month, answer, week, whole] = await Promise.all(Object.values(asks("/history", params, store.today)).map(get));
  const past = month.rows.filter((row) => row.from <= today);
  const stop = past.some((row) => row.from === day) ? day : past.at(-1)?.from;
  const turn = (by) => () => go({ month: earliest(addMonths(at().first, by), today).slice(0, 7) });
  const to = (by) => ({ "data-turns": true, "data-to": changed({ month: addMonths(first, by).slice(0, 7) }) });
  /** The day is chosen at once, and what it had follows. */
  const choose = (chosen) => {
    for (const other of document.querySelectorAll("#days [aria-pressed]")) other.setAttribute("aria-pressed", String(other.dataset.day === chosen));
    return go({ day: chosen, month: first.slice(0, 7) });
  };
  const now = first === monthStart(today);
  // So that neither column has a hole in it (app.css).
  const many = answer.entries.length;
  return [
    h("div", { class: `beside month-and-day ${many < 2 ? "few" : many < 5 ? "some" : ""}` },
      h("section", { class: "panel", id: "month-of-days" },
        h("div", { class: "mhead" }, h("h2", {}, monthName(first)), h("div", { class: "ways" },
          !now && button("This Month", null, () => go({ month: null, day: null }), { id: "this-month", class: "plain", "data-to": changed({ month: null, day: null }) }),
          pager("Month", ["Earlier month", turn(-1), { id: "earlier-months", ...to(-1) }], ["Later month", turn(1), { id: "later-months", ...to(1), disabled: now }]))),
        calendar(first, month, day, stop, choose),
        past.length > 0 && h("p", { class: "sub" }, legend(past, month.titles))),
      oneDay(day, answer, context),
      // Nothing in either, nor before: rows of zeros would say nothing.
      [week, whole].some((sum) => sum.seconds || sum.cards || sum.characters || sum.previous.seconds) && h("div", { class: "sums" }, summary("week", week), summary("month", whole))),
    month.titles.length > 0 && h("section", { class: "panel", id: "went" }, h("h2", {}, `What ${monthName(first).split(" ")[0]} Went Into`), covers(month.titles.slice(0, 12)),
      month.titles_in_all > 12 && h("p", { class: "sub" }, `And ${count(month.titles_in_all - 12, "more title", "more titles")} with less time.`)),
  ];
}
