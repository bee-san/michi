// Goals: the one for each day in large, the others, those with an end, the last
// week, the last 30 days, what is ahead, and the milestones as a road with a stretch for each step.

import { addDays, button, clock, count, dayShort, get, h, icon, length, minutes, num, partsOf, span, store } from "./kit.js";
import { atGoal, bar, covers, done, goalDays, huge, longestOf, mid, midTime, milestoneName, newMilestones } from "./parts.js";
import { GOALS, addGoal, editGoal, goalName } from "./dialogs.js";
import { achievementsPanel } from "./achievements.js";
import { chart } from "./chart.js";
import { earlierPlan, headingPanel, isEarlier, plansPanel, restPanel } from "./plans.js";
import { TIME_STEPS, labelSteps, named, timeAxis } from "./charts.js";
import { readRecaps, recapPanel } from "./recaps.js";
import { openWrapped, wrappedPanel } from "./wrapped.js";

const amount = (kind, n) => {
  const { unit } = GOALS[kind];
  return unit === "minutes" ? minutes(n) : unit === "days" ? count(n, "day", "days") : num(n);
};
const change = (goal, reload, props = {}) => button("Edit", "pencil", () => editGoal(goal, reload), { "aria-label": `Edit goal: ${goalName(goal)}`, id: `goal-${goal.kind}-${goal.activity_id ?? "all"}`, ...props });

/* ---------- The goals ---------- */

/** The goal itself is the large number: what they want, whatever today is like. */
function daily(goal, reload) {
  const { goal: today } = store.today;
  const of = `${minutes(goal.done)} of ${minutes(goal.target)} today`;
  return h("section", { class: "panel aim", id: "daily", "aria-label": "The goal for each day" },
    huge(partsOf(goal.target * 60), `${minutes(goal.target)} of Japanese a day`, h("small", { class: "every" }, "a day")),
    bar(goal.done / goal.target, of),
    h("p", { class: "say" }, goal.reached && h("i", { class: "seal" }, icon("check", 18)), h("b", {}, of),
      goal.reached ? `, reached${today?.reached_at ? ` at ${clock(today.reached_at)}` : ""}.` : `. ${goal.text}`),
    h("div", { class: "ways" }, change(goal, reload, { class: "line" })));
}

function other(goal, reload) {
  const when = goal.kind.startsWith("weekly") ? "this week" : "today";
  const of = `of ${amount(goal.kind, goal.target)} ${when}`;
  const words = h("span", {}, of);
  return h("li", { class: "goal" }, h("h3", {}, goalName(goal)),
    GOALS[goal.kind].unit === "minutes" ? midTime(goal.done * 60, words) : mid([[goal.done, goal.kind === "weekly_days" && (goal.done === 1 ? "day" : "days")]], words),
    bar(goal.done / goal.target, `${amount(goal.kind, goal.done)} ${of}`),
    goal.reached ? done("Reached") : h("p", {}, goal.text),
    change(goal, reload, { class: "plain" }));
}

/* ---------- The last days and weeks ---------- */

/** Each day next to the goal that it had. A day before there was one has none to
 * be measured by. */
function lately(sent, streak) {
  const rows = sent.map((row, i) => ({ ...row, ...named(row, "day", 30), place: i }));
  const at = goalDays(streak.goal_days_last_30);
  // “1 day.” would only say the number above once more.
  const said = [streak.text !== "1 day." && streak.text, streak.longest > streak.days && streak.days > 0 && `The longest streak was ${count(streak.longest, "day", "days")}.`].filter(Boolean);
  return chart({
    id: "lately",
    title: "The Last 30 Days",
    figures: at ? [[streak.goal_days_last_30.reached]] : [[streak.at_goal_last_30]],
    words: at ? `${streak.goal_days_last_30.set === 1 ? "of 1 day" : `of ${num(streak.goal_days_last_30.set)} days`} at goal` : "of 30 days with Japanese",
    sub: said.length > 0 && said.join(" "),
    rows,
    value: (row) => row.seconds,
    now: (row) => row.from === store.today.day,
    target: (row) => row.target && row.target * 60,
    sizes: TIME_STEPS,
    axis: timeAxis,
    tell: (row) => [["", row.seconds ? length(row.seconds) : row.from === store.today.day ? "nothing yet" : row.rest_days ? "a rest day" : "a day off"], ...(atGoal(row) ? [["", "goal reached"]] : [])],
    columns: [["Day", (row) => row.name], ["Time", (row) => length(row.seconds)], ["Goal", (row) => (row.target ? minutes(row.target) : "–")], ["Reached", (row) => (atGoal(row) ? "Yes" : row.rest_days ? "Rest day" : "–")]],
    steps: labelSteps("day", 30),
    height: 130,
    empty: "The days appear here once some time is logged.",
  });
}

function weeks({ week, best_day, best_week }, last) {
  const most = Math.max(week.seconds, last.seconds, 1);
  const row = (name, seconds, colour = "past") => h("li", {},
    h("p", { class: "lbl" }, h("span", {}, name), " ", h("b", {}, length(seconds))),
    bar(seconds / most, `${name}: ${length(seconds)}`, colour));
  return h("section", { class: "panel", id: "weeks" }, h("h2", {}, "This Week and Last"),
    week.pace && h("p", {}, week.pace.text),
    h("ul", { class: "compare" },
      row("This week so far", week.seconds, ""),
      // Once the week is nearly over, both would say the same.
      last.seconds - week.same_point_last_week >= 60 && row("Last week at this point", week.same_point_last_week),
      row(last.seconds - week.same_point_last_week >= 60 ? "All of last week" : "Last week", last.seconds)),
    best_day && h("p", { class: "sub" }, `The best day had ${length(best_day.seconds)}, on ${dayShort(best_day.day)}.`, best_week && ` Best week ${length(best_week.seconds)}, ${span(best_week.from, addDays(best_week.from, 6))}.`));
}

/* ---------- Milestones ---------- */

/** 2,108,307 is more than a small label can hold. */
const about = (n) => (n >= 1000000 ? `${(n / 1000000).toFixed(1)} million` : num(n));

const LANES = [
  ["hours", "Hours", (n) => `${num(n)} h`],
  ["characters", "Characters", (n) => (n >= 1000000 ? `${n / 1000000} million` : num(n))],
  ["cards", "Cards", num],
  ["streak", "Days in a Row", (n) => `${num(n)} days`],
];

function milestones({ reached, next }) {
  const oldest = reached.toReversed();
  const step = (label, share, words, says) => h("li", { class: share < 1 ? "next" : "" }, h("b", {}, label), bar(share, says ?? `${label}, reached`), h("span", { class: "sub" }, words));
  const lane = ([kind, name, label]) => {
    const mine = oldest.filter((milestone) => milestone.key.startsWith(`${kind}:`));
    const to = next.find((milestone) => milestone.key.startsWith(`${kind}:`));
    return h("div", { class: "lane" }, h("h3", {}, name), h("ol", { class: "steps" },
      mine.map((milestone) => step(label(Number(milestone.key.split(":")[1])), 1, dayShort(milestone.day))),
      to && step(label(to.target), Math.min(to.done / to.target, 0.99), to.done ? `${about(to.left)} to go` : "Up next", `${num(to.done)} of ${label(to.target)}`)));
  };
  const finished = oldest.filter((milestone) => milestone.key.startsWith("finished:"));
  const others = oldest.filter((milestone) => !finished.includes(milestone) && !LANES.some(([kind]) => milestone.key.startsWith(`${kind}:`)));
  return h("section", { class: "panel", id: "milestones" }, h("h2", {}, "Milestones"),
    h("p", {}, reached.length ? `${num(reached.length)} reached.` : "None reached yet."),
    finished.length > 0 && h("div", { class: "lane finished" }, h("h3", {}, "Finished"),
      covers(finished.toReversed().map((milestone) => ({ ...milestone, id: milestone.title_id ?? milestone.key.slice(9), title: milestone.name.replace(/^Finished /, "") })),
        (milestone) => h("span", { class: "ok" }, icon("check", 16), dayShort(milestone.day)))),
    LANES.map(lane),
    others.length > 0 && h("div", { class: "lane" }, h("h3", {}, "Firsts and Bests"), h("ul", { class: "firsts" }, others.map((milestone) => h("li", {}, h("b", {}, milestoneName(milestone)), h("span", { class: "sub" }, dayShort(milestone.day)))))));
}

export async function view({ reload, params }) {
  const today = store.today.day;
  const [answer, reached, earned, week, recaps, { rows }] = await Promise.all([get("/goals"), get("/milestones"), get("/achievements"), get("/stats/summary?range=week"), readRecaps(), get(`/stats/series?by=day&from=${addDays(today, -29)}&to=${today}`)]);
  const { goals, earlier, plans, heading, rest_days } = answer;
  const over = plans.filter(isEarlier).toReversed();
  const ahead = headingPanel(heading);
  const rest = restPanel(rest_days, reload);
  const add = (props, kind) => button("Add Goal", "add", () => addGoal(goals, reload, kind), { id: "add-goal", ...props });
  const main = goals.find((goal) => goal.kind === "daily_minutes" && !goal.activity_id);
  const others = goals.filter((goal) => goal !== main);
  const some = rows.some((row) => row.seconds);
  const recap = recapPanel(recaps, reload);
  const wrapped = wrappedPanel();
  // A link to the cards of a time. They open over the page.
  if (params.get("wrapped")) setTimeout(() => openWrapped(params.get("wrapped"), "wrapped-other"));
  return [
    newMilestones(store.today.milestones_new),
    h("div", { class: "beside" },
      main ? daily(main, reload) : h("section", { class: "panel start" }, h("h2", {}, "No Daily Goal Yet"),
        h("p", {}, "Start with time each day, even 10 minutes. The streak counts the days that reach it. Until then, any day with a minute of Japanese counts."),
        add({ class: "primary" })),
      some && weeks(answer, week.previous)),
    others.length > 0 && h("section", { class: "panel" }, h("h2", {}, "Other Goals"), h("ul", { class: "goals" }, others.map((goal) => other(goal, reload)))),
    main && h("div", { class: "ways" }, add()),
    plansPanel(plans, reload),
    recap && wrapped ? h("div", { class: "beside looking-back" }, recap, wrapped) : wrapped,
    some && lately(rows, answer.streak),
    ahead ? h("div", { class: "beside" }, ahead, rest) : rest,
    achievementsPanel(earned),
    milestones(reached),
    earlier.length + over.length > 0 && h("details", { class: "panel", id: "earlier" }, h("summary", {}, "Earlier Goals"),
      h("ul", { class: "plain-list" }, over.map(earlierPlan), earlier.map((goal) =>
        h("li", {}, h("span", {}, goalName(goal), h("span", { class: "sub" }, span(goal.from, goal.to))), h("b", {}, amount(goal.kind, goal.target)))))),
  ];
}
