// Today, all at a glance: the title they are on with its cover, the day, the week
// next to the one before, the cards, and every day of the last months.

import { addDays, button, clock, dayLong, get, h, icon, length, memory, minutes, num, partsOf, store, weekday } from "./kit.js";
import { atGoal, bar, dayBar, done, entryList, mid, newAchievements, newMilestones } from "./parts.js";
import { addGoal } from "./dialogs.js";
import { titleNow, titleOn } from "./now.js";
import { partsOfToday } from "./plans.js";
import { regular, year, yearDays } from "./year.js";

/** Whether the goal has just been reached. Each browser says it once a day. */
function justReached({ day, goal }) {
  if (!goal?.reached || document.visibilityState !== "visible" || memory.read().reached === day) return false;
  memory.write({ reached: day });
  return true;
}

/** The number a page begins with. */
const figure = (seconds, said, small) => h("p", { class: `figure ${small ? "small" : ""}` }, h("span", { class: "vh" }, `${length(seconds)} ${said}`),
  h("span", { "aria-hidden": "true" }, partsOf(seconds).map(([n, unit]) => h("span", {}, num(n), h("small", {}, unit)))));

/** The goal, small: what is left of it, or a way to have one. */
function goalLine({ goal, seconds, streak }, goals, reload) {
  if (!goal) return h("p", { class: "no-goal" }, button("Set Daily Goal", "goals", () => addGoal(goals, reload), { class: "plain", id: "set-goal" }));
  const extra = seconds - goal.target * 60;
  return [
    h("p", { class: "toward" }, goal.reached && h("i", { class: "seal" }, icon("check", 18)), h("b", {}, goal.reached ? `Goal of ${minutes(goal.target)} reached` : goal.text),
      goal.reached ? ` at ${clock(goal.reached_at)}.${extra >= 60 ? ` The last ${length(extra)} are extra.` : ""}` : ` The goal is ${minutes(goal.target)} a day.`),
    streak.days > 0 && h("p", { class: "sub" }, streak.text)];
}

/** This week and last week, day by day. */
function weeks(today, recent) {
  const first = today.week.from;
  const of = (day) => recent.find((row) => row.from === day);
  const days = Array.from({ length: 7 }, (_, i) => addDays(first, i)).map((day) => ({ day, row: of(day), then: of(addDays(day, -7)) }));
  const sum = (rows, what) => rows.reduce((all, row) => all + (row?.[what] ?? 0), 0);
  return {
    days,
    most: Math.max(3600, ...days.flatMap(({ row, then }) => [row?.seconds ?? 0, then?.seconds ?? 0, (row?.target ?? 0) * 60])),
    now: (what) => sum(days.map(({ row }) => row), what),
    then: (what) => sum(days.map(({ then }) => then), what),
  };
}

/** What is said about the week below its number. */
const weekWords = ({ week, goal }) => [
  week.target && h("p", {}, `${num(week.percent)}% of ${minutes(week.target)}. `, week.text),
  !week.target && goal && h("p", {}, `${week.days_at_goal} of 7 days at goal.`),
  week.pace && h("p", { class: "sub" }, week.pace.text)];

/** Cards and characters: the week, and what of it was today. */
function counts(today, both, recent, goals) {
  const line = (what, words, kind) => {
    const [week, last, value] = [both.now(what), both.then(what), today[what]];
    const goal = goals.find((goal) => goal.kind === kind);
    if (!week && !last && !goal) return null;
    return h("div", { class: "count" }, mid([[week]], h("span", {}, `${words} this week`)),
      h("p", { class: "sub" }, `${goal ? `${num(value)} of ${num(goal.target)} today, ` : value ? `${num(value)} today, ` : ""}${num(last)} in all of last week.`),
      goal && [bar(goal.done / goal.target, `${num(goal.done)} of ${num(goal.target)} today`),
        goal.reached ? done(`Goal of ${num(goal.target)} reached`) : h("p", {}, goal.text)]);
  };
  const known = recent.findLast((row) => row.known_cards)?.known_cards;
  return h("section", { class: "counts", id: "counts" }, h("h2", {}, "Cards"),
    line("cards", "reviewed", "daily_cards") ?? h("p", { class: "sub" }, "No reviews in the last two weeks."),
    line("characters", "characters read", "daily_characters"),
    known > 0 && h("p", {}, h("b", {}, num(known)), " cards known"),
    today.cards_mined > 0 && h("p", { class: "sub" }, `${num(today.cards_mined)} mined today from what was read or watched.`));
}

/** How far apart the lines of the scale are, for one or two of them. */
const APART = [1800, 3600, 7200, 10800, 21600, 28800];

/** Seven days as lines, each above the same day a week ago, and all on one scale. */
function weekLines(today, { days, most }, leads, narrow) {
  const part = (seconds) => `${Math.min(100, (seconds / most) * 100)}%`;
  const line = (kind, row) => h("i", { class: kind, style: { width: row?.seconds ? `max(3px, ${part(row.seconds)})` : "0" } });
  // Not one at the very end, where its number would have no room.
  const end = most * 0.94;
  const apart = APART.find((apart) => end / apart < 3);
  const scale = Array.from({ length: Math.floor(end / apart) }, (_, i) => (i + 1) * apart);
  const time = ({ day, row }) => {
    if (row?.seconds) return [atGoal(row) && [icon("check", 16), h("span", { class: "vh" }, "Goal reached, ")], length(row.seconds)];
    // That there is nothing yet today, the page says once, in large.
    const open = !row ? "Still to come" : day === today.day && "Not yet";
    return h("span", { class: "quiet" }, open ? [h("span", { "aria-hidden": "true" }, "–"), h("span", { class: "vh" }, open)] : "None");
  };
  const key = (kind, name) => h("th", { scope: "col" }, h("i", { class: `key ${kind}`, "aria-hidden": "true" }), name);
  return h("section", { class: `panel this-week ${narrow ? "narrow" : ""}`, id: "week" },
    h("div", { class: "in-words" }, h("h2", {}, "This Week"), figure(today.week.seconds, "this week", !leads), weekWords(today), regular(today.streak)),
    h("table", {}, h("thead", {}, h("tr", {}, h("td", {}),
      h("td", { class: "lines", "aria-hidden": "true" }, h("div", {}, scale.map((seconds) => h("span", { style: { left: part(seconds) } }, length(seconds))))),
      key("this", "This week"), key("last", "Last week"))),
    h("tbody", {}, days.map((each) => h("tr", { class: each.day === today.day ? "is-today" : "" },
      h("th", { scope: "row" }, weekday(each.day)),
      h("td", { class: "lines", "aria-hidden": "true" }, h("div", {}, scale.map((seconds) => h("i", { class: "rule", style: { left: part(seconds) } })), line("this", each.row), line("last", each.then))),
      h("td", {}, time(each)),
      h("td", { class: "quiet" }, each.then?.seconds ? length(each.then.seconds) : "None"))))));
}

/** The day itself. With nothing in it yet, this is the one place that says so. */
function dayPanel(today, goals, reload, log) {
  if (!today.seconds) return h("section", { class: "panel this-day", id: "day" }, h("h2", {}, "Nothing Yet Today"),
    h("p", { class: "sub" }, today.first_day ? "Anki reviews arrive after it syncs." : "Start a timer, add time, or open Anki. Its reviews arrive after it syncs."), goalLine(today, goals, reload), partsOfToday(today.plans, reload));
  return h("section", { class: `panel this-day leads ${justReached(today) ? "arrives" : ""}`, id: "day" }, h("h2", {}, "Time Today"), figure(today.seconds, "of Japanese today"),
    goalLine(today, goals, reload), (today.goal || today.activities.length > 1) && dayBar(today), partsOfToday(today.plans, reload), log);
}

/** Draws the page again from the last answers. A part that didn't change stays
 * on the page, with buttons from an earlier time, so they all come here. */
let latest;

export async function view({ params, go, reload, draw }) {
  const { today } = store;
  const asked = params.get("until");
  const until = /^\d{4}-\d\d-\d\d$/.test(asked) && asked < today.day ? asked : today.day;
  const [from, to] = yearDays(until);
  const days = async (from, to) => (await get(`/stats/series?by=day&from=${from}&to=${to}`)).rows;
  const now = until === today.day;
  const [{ goals }, rows, lately] = await Promise.all([get("/goals"), days(from, to), now ? null : days(addDays(today.week.from, -7), today.day)]);
  const recent = lately ?? rows;
  const both = weeks(today, recent);
  const timer = today.timer && `Timer: ${today.timer.title || today.timer.activity}`;

  const page = () => {
    const title = titleOn(today.titles);
    const about = title && titleNow(today.titles, { reload, turn: (said) => latest(said) });
    const log = today.entries.length > 0 && h("section", { class: "log" }, h("h2", {}, "Today’s Entries"), entryList(today.entries, reload));
    const counted = counts(today, both, recent, goals);
    const months = year(rows, { go, until });
    return {
      nodes: [
        h("p", { class: "when" }, dayLong(today.day), timer && h("span", { class: "phone" }, timer)),
        newMilestones(today.milestones_new),
        newAchievements(today.achievements_new),
        h("div", { class: "overview" }, title ? [
          h("div", { class: "wide-side" }, about, weekLines(today, both, !today.seconds), counted),
          h("div", {}, dayPanel(today, goals, reload, log)),
        ] : today.seconds ? [h("div", {}, dayPanel(today, goals, reload, log), counted), h("div", {}, weekLines(today, both, false, true))]
          : [h("div", { class: "wide-side" }, weekLines(today, both, true)), h("div", {}, dayPanel(today, goals, reload, log), counted)]),
        months,
      ],
    };
  };
  latest = (said) => draw(page(), said);
  return page();
}
