// Charts, for Anki: how much was remembered, where the cards stand, how long the
// reviews took, what comes back, and what became of the cards they mined.

import { changed, unitFor } from "./asks.js";
import { choices, count, dayNumber, dayShort, daysBetween, get, h, length, monthName, monthShort, num, partsOf, signed, store } from "./kit.js";
import { bar, facts, huge, inJapanese, swatch, thumb } from "./parts.js";
import { chart, zoomHelp } from "./chart.js";
import { NOT_YET, PER, TIME_STEPS, labelSteps, rowsOf, timeAxis } from "./charts.js";

/** How many titles and decks show before the others are folded away. */
const FEW = 6;

const TREND = { day: "the 4 weeks up to each day", week: "the 3 months up to each week", month: "the 6 months up to each month" };

/** The parts of a stack: what they are called, their colour, and what that means. */
const STAGES = [
  ["mature", "Mature", 0, "They come back after 3 weeks or more"],
  ["young", "Young", 2, "They come back within 3 weeks"],
  ["learning", "Learning", 3, "In their first steps, or in them again"],
  ["new", "New", 7, "Not studied yet"],
];
const MINED = [["known", "Known", 0], ["studied", "Studied", 2], ["new", "Not Studied Yet", 7], ["suspended", "Suspended", 4]];

/** 9 s, 21.4 s or 1 min 5 s. */
const short = (seconds) => {
  const whole = Math.round(seconds);
  return whole >= 60 ? `${Math.floor(whole / 60)} min ${whole % 60} s` : `${num(seconds)} s`;
};

/** What the colours of a stack mean and how much each part is, in one. */
function key(parts) {
  const most = Math.max(...parts.map((part) => part.n), 1);
  return h("ul", { class: "shares keys" }, parts.map(({ name, slot, n, sub }) => h("li", {}, h("div", { class: "share" },
    slot === undefined ? h("i", {}) : swatch(slot),
    h("span", { class: "what" }, h("b", {}, name), sub && h("span", { class: "sub" }, sub), bar(n / most, `${name}: ${count(n, "card", "cards")}`, slot === undefined ? "" : `c${slot}`)),
    h("span", { class: "len" }, num(n))))));
}

/* ---------- Over time ---------- */

/** The large number, and what happened next to it. */
function whole(answer, rows, days) {
  const known = rows.filter((row) => row.known !== null);
  if (!known.length) return null;
  const today = store.today.day;
  const [first, last] = [known[0], known.at(-1)];
  const over = answer.to < today;
  const said = [
    ` known ${last.known === 1 ? "card" : "cards"}${over ? ` at the end of ${days > 1 ? dayShort(answer.to) : "the day"}` : ""}${rows.length > 1 ? `, ${signed(last.known - first.known)} since ${dayShort(first.to < today ? first.to : today)}` : ""}.`,
    answer.cards > 0 ? `${count(answer.cards, "card", "cards")} reviewed${answer.seconds > 0 ? ` in ${length(answer.seconds)}` : ""}.` : "No reviews in this period.",
  ];
  return h("section", { class: "panel whole", "aria-label": "Known cards" }, huge([[last.known]], num(last.known)),
    h("div", { class: "say" }, h("p", {}, said.join(" ").trim()), h("p", { class: "sub" }, "A card is known if it was right on the first try of the last two days it came up.")));
}

const remembered = (answer, shared) => chart({
  ...shared,
  id: "retention",
  title: "Cards Remembered",
  figures: answer.retention !== null && [[answer.retention]],
  words: "of 100 cards were remembered when they came back",
  value: (row) => (row.future ? null : row.retention),
  trend: (row) => row.retention_trend,
  axis: (n) => `${num(n)}%`,
  tell: (row) => row.future ? NOT_YET : [
    ["", row.retention === null ? (row.due ? "too few cards to say" : "no card came back") : `${row.retention} of 100 cards`],
    ...(row.due ? [["Came back", num(row.due)]] : []),
    ...(row.retention_trend === null ? [] : [["Trend", `${row.retention_trend} of 100`]]),
  ],
  columns: [
    [shared.column, (row) => row.name],
    ["Of 100 Cards", (row) => row.retention ?? "–"],
    ["Trend", (row) => row.retention_trend ?? "–"],
    ["Came Back", (row) => num(row.due)],
    ["Remembered", (row) => num(row.remembered)],
  ],
  legend: [[`One ${answer.by}`, "dotkey"], ...(answer.rows.some((row) => row.retention_trend !== null) ? [[`Trend: ${TREND[answer.by]}`, "linekey"]] : [])],
  empty: "Too few cards came back in this period to say how many were remembered. Choose a longer one.",
});

function stages(rows, shared, { params, go }) {
  const past = rows.filter((row) => row.mature !== null);
  const last = past.at(-1);
  const all = params.get("cards") === "all";
  const shown = all ? STAGES : STAGES.slice(0, 3);
  const sum = (row) => shown.reduce((sum, [name]) => sum + row[name], 0);
  const lines = last && [
    ...STAGES.map(([name, label, slot, sub]) => ({ name: label, slot: all || name !== "new" ? slot : undefined, n: last[name], sub })),
    ...(last.suspended === null ? [] : [{ name: "Suspended", n: last.suspended, sub: "Not in the chart" }]),
  ];
  return chart({
    ...shared,
    id: "stages",
    title: "Where the Cards Stand",
    figures: last && [[sum(last)]],
    words: all ? "cards in use" : "cards you have started",
    control: choices("cards", "Which cards", [["started", "Started"], ["all", "All"]], all ? "all" : "started", (value) => go({ cards: value }), (value) => changed({ cards: value })),
    value: (row) => (row.future || row.mature === null ? null : sum(row)),
    parts: (row) => (row.mature === null ? [] : shown.map(([name, , slot]) => [slot, row[name]])),
    axis: (n) => (n >= 10000 ? `${num(n / 1000)}k` : num(n)),
    tell: (row) => row.future ? NOT_YET : row.mature === null ? [["", "no cards yet"]] : [["", count(sum(row), "card", "cards")], ...shown.map(([name, label, slot]) => [label, num(row[name]), slot])],
    columns: [[shared.column, (row) => row.name], ...STAGES.map(([name, label]) => [label, (row) => num(row[name])]), ["Suspended", (row) => (row.suspended === null ? "–" : num(row.suspended))]],
    below: last && key(lines),
    height: 220,
    empty: "No cards in this period.",
  });
}

const reviewTime = (answer, shared, days) => chart({
  ...shared,
  id: "review-time",
  title: `Review Time per ${PER[answer.by]}`,
  figures: partsOf(answer.seconds),
  words: [days > 1 && `${length(answer.seconds / days)} a day`, answer.seconds_a_card !== null && `${short(answer.seconds_a_card)} a card`].filter(Boolean).join(", "),
  value: (row) => (row.future ? null : row.seconds),
  sizes: TIME_STEPS,
  axis: timeAxis,
  tell: (row) => row.future ? NOT_YET : [
    ["", row.seconds ? length(row.seconds) : "no reviews"],
    ...(row.cards ? [["Cards", num(row.cards)]] : []),
    ...(row.seconds_a_card === null ? [] : [["Each card", short(row.seconds_a_card)]]),
  ],
  columns: [
    [shared.column, (row) => row.name],
    ["Time", (row) => length(row.seconds)],
    ["Cards", (row) => num(row.cards)],
    ["Answers", (row) => num(row.answers)],
    ["Time per Card", (row) => (row.seconds_a_card === null ? "–" : short(row.seconds_a_card))],
  ],
  empty: "No reviews in this period.",
});

/* ---------- What comes back ---------- */

function coming({ ready, next_7_days, next_30_days, days, read_at }) {
  const now = ready > 0 && `${count(ready, "card is", "cards are")} ready now.`;
  const rows = days.map((row, i) => ({ ...row, name: dayShort(row.day), tick: `${dayNumber(row.day)} ${monthShort(row.day)}`, place: i }));
  return chart({
    id: "coming",
    title: "The Next 30 Days",
    figures: [[next_30_days]],
    words: `${next_30_days === 1 ? "card comes" : "cards come"} back, ${num(next_7_days)} within a week`,
    sub: now,
    rows,
    value: (row) => row.cards,
    axis: num,
    tell: (row) => [["", count(row.cards, "card", "cards")]],
    columns: [["Day", (row) => row.name], ["Cards", (row) => num(row.cards)]],
    steps: [1, 2, 3, 5, 7, 10, 14],
    empty: [now, read_at ? " No other card comes back in the next 30 days." : "No cards yet."],
  });
}

/* ---------- Mining ---------- */

const mining = (answer, shared) => chart({
  ...shared,
  id: "mining",
  title: "Cards Mined per 10,000 Characters",
  figures: answer.mined_per_10000 !== null && [[answer.mined_per_10000]],
  words: "cards for every 10,000 characters",
  sub: `${count(answer.cards_mined, "card", "cards")} from ${num(answer.characters)} characters in GameSentenceMiner and LearnFromGames.`,
  value: (row) => (row.future ? null : row.mined_per_10000),
  trend: (row) => row.mined_trend,
  axis: num,
  tell: (row) => row.future ? NOT_YET : [
    ["", row.mined_per_10000 === null ? (row.characters ? "too little reading to say" : "nothing read there") : `${num(row.mined_per_10000)} for 10,000 characters`],
    ...(row.characters ? [["Mined", num(row.cards_mined)], ["Characters", num(row.characters)]] : []),
    ...(row.mined_trend === null ? [] : [["Trend", num(row.mined_trend)]]),
  ],
  columns: [
    [shared.column, (row) => row.name],
    ["For 10,000 Characters", (row) => (row.mined_per_10000 === null ? "–" : num(row.mined_per_10000))],
    ["Trend", (row) => (row.mined_trend === null ? "–" : num(row.mined_trend))],
    ["Cards Mined", (row) => num(row.cards_mined)],
    ["Characters", (row) => num(row.characters)],
  ],
  legend: [[`One ${answer.by}`, "dotkey"], ...(answer.rows.some((row) => row.mined_trend !== null) ? [[`Trend: ${TREND[answer.by]}`, "linekey"]] : [])],
  empty: "",
});

/** The months up to the end of the period: a year of them, or all. */
function minedMonths(mined, to, range) {
  const months = mined.filter(({ month }) => month <= to.slice(0, 7)).slice(range === "all" ? 0 : -12);
  if (!months.length) return null;
  const rows = months.map((row) => {
    const day = `${row.month}-01`;
    return { ...row, name: monthName(day), tick: row.month.endsWith("-01") ? row.month.slice(0, 4) : monthShort(day), place: Number(row.month.slice(0, 4)) * 12 + Number(row.month.slice(5)) - 1 };
  });
  const total = (name) => rows.reduce((sum, row) => sum + row[name], 0);
  return chart({
    id: "mined",
    title: "Mined Cards by Month",
    figures: [[total("known")]],
    words: `of ${num(total("cards"))} are known by now`,
    sub: `${rows.length > 1 ? `${rows[0].name} to ${rows.at(-1).name}` : rows[0].name}, without imported decks.`,
    rows,
    value: (row) => row.cards,
    parts: (row) => MINED.map(([name, , slot]) => [slot, row[name]]),
    axis: num,
    tell: (row) => [["", `${num(row.cards)} mined`], ...MINED.filter(([name]) => row[name] > 0).map(([name, label, slot]) => [label, num(row[name]), slot])],
    columns: [["Month", (row) => row.name], ["Mined", (row) => num(row.cards)], ...MINED.map(([name, label]) => [label, (row) => num(row[name])])],
    below: h("ul", { class: "legend" }, MINED.filter(([name]) => total(name) > 0).map(([name, label, slot]) => h("li", {}, swatch(slot), `${label} `, h("b", {}, num(total(name)))))),
    steps: [1, 3, 6, 12, 24, 60],
    height: 220,
  });
}

/** Titles or decks with their cards. */
function origins(id, title, sub, all, lead) {
  if (!all.length) return null;
  const row = (origin) => {
    const inside = [lead?.(origin), h("span", { class: "what" }, h("b", { class: "theirs", ...inJapanese(origin.title ?? origin.name) }, origin.title ?? origin.name),
      origin.known > 0 && h("span", { class: "sub" }, `${num(origin.known)} known`)), h("span", { class: "len" }, count(origin.cards, "card", "cards"))];
    return h("li", {}, origin.title_id ? h("a", { class: "share", href: `/shelf?title=${origin.title_id}` }, inside) : h("div", { class: "share" }, inside));
  };
  const list = (origins) => h("ul", { class: `shares of-cards ${lead ? "" : "bare"}` }, origins.map(row));
  return h("section", { class: "panel", id }, h("h2", {}, title), sub && h("p", { class: "sub" }, sub), list(all.slice(0, FEW)),
    all.length > FEW && h("details", { id: `${id}-more` }, h("summary", {}, `${num(all.length - FEW)} More`), list(all.slice(FEW))));
}

/** Two parts next to each other, or the only one there is on its own. */
export const pair = (...parts) => {
  const there = parts.filter(Boolean);
  return there.length > 1 ? h("div", { class: "beside" }, there) : there;
};

/* ---------- A single day ---------- */

const oneDay = (answer) => h("section", { class: "panel", id: "anki-day" }, h("h2", {}, "The Reviews"), facts(
  ["Cards", num(answer.cards), `${count(answer.answers, "answer", "answers")}`],
  ["Time", length(answer.seconds), answer.seconds_a_card !== null && `${short(answer.seconds_a_card)} a card`],
  answer.retention !== null && ["Remembered", `${answer.retention} of 100`, `${count(answer.due, "card", "cards")} came back`],
  answer.cards_mined > 0 && ["Cards mined", num(answer.cards_mined)]));

export async function ankiCharts(range, from, to, zoom, unzoom, context, asked) {
  const today = store.today.day;
  const covered = daysBetween(from, to) + 1;
  const by = unitFor(covered);
  const [answer, next, now] = await Promise.all([get(asked.answer), get(asked.coming), get(asked.cards)]);
  const rows = rowsOf(answer.rows, by, covered);
  if (!now.cards && !rows.some((row) => row.cards)) {
    return [h("section", { class: "panel" }, h("h2", {}, "No Cards Yet"), h("p", { class: "empty" }, "They are here within 15 minutes after Anki syncs."))];
  }
  const shared = { rows, now: (row) => by === "day" && row.from === today, steps: labelSteps(by, covered), column: PER[by], zoom, unzoom };
  // Days still to come don't make the average smaller.
  const days = Math.max(1, daysBetween(from, to < today ? to : today) + 1);
  const some = answer.rows.some((row) => row.mined_per_10000 !== null);
  return [
    whole(answer, rows, covered),
    covered === 1 ? answer.cards > 0 && oneDay(answer) : [
      remembered(answer, shared),
      zoomHelp(),
      stages(rows, shared, context),
    ],
    pair(covered > 1 && reviewTime(answer, shared, days), to >= today && coming(next)),
    pair(covered > 1 && some && mining(answer, shared), minedMonths(now.mined, to, range)),
    origins("card-titles", "Titles on the Cards", null, now.titles, thumb),
    origins("card-decks", "Decks", "Without those that are left out in Settings.", now.decks),
  ];
}
