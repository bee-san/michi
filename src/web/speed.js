// How fast they read: over time, by title and by the hour. One kind of reading
// at a time, since a page of a novel and a line of a game aren't read alike.

import { dayShort, h, length, num, store } from "./kit.js";
import { inJapanese, thumb } from "./parts.js";
import { chart } from "./chart.js";

/** How many titles show before the others are folded away. */
const FEW = 6;

/** “9.5k” next to “10k”, and not “9,500”. */
const thousands = (n) => (n ? `${n / 1000}k` : "0");

const TREND = { day: "the 4 weeks up to each day", week: "the 3 months up to each week", month: "the 6 months up to each month" };

export function overTime(answer, kind, shared) {
  const found = new Map(kind.rows.map((row) => [row.from, row]));
  const of = (row) => found.get(row.from);
  const { faster } = kind;
  // The news is about today, so it has no place in a year long ago.
  const now = faster && answer.to >= store.today.day;
  const none = (row) => (of(row).seconds ? "too little reading for a speed" : "nothing read");
  return chart({
    ...shared,
    id: "speed",
    title: "Reading Speed",
    sub: shared.sub ?? [
      `${kind.activity}: ${num(kind.speed ?? 0)} characters an hour, over ${length(kind.seconds)} of reading.`,
      now && ` ${num(faster.now.speed)} in the last 4 weeks, ${num(faster.before.speed)} in the 4 weeks up to ${dayShort(faster.before.to)}.`,
    ],
    news: now && faster.text,
    value: (row) => (row.future ? null : of(row).speed),
    trend: (row) => of(row).trend,
    axis: thousands,
    tell: (row) => row.future ? [["", "still to come"]] : [
      ["", of(row).speed === null ? none(row) : `${num(of(row).speed)} characters an hour`],
      ...(of(row).seconds ? [["Read for", length(of(row).seconds)]] : []),
      ...(of(row).trend === null ? [] : [["Trend", num(of(row).trend)]]),
    ],
    columns: [
      [shared.column, (row) => row.name],
      ["Characters an Hour", (row) => num(of(row).speed)],
      ["Trend", (row) => (of(row).trend === null ? "–" : num(of(row).trend))],
      ["Read For", (row) => length(of(row).seconds)],
    ],
    legend: [[`One ${answer.by}`, "dotkey"], ...(kind.rows.some((row) => row.trend !== null) ? [[`Trend: ${TREND[answer.by]}`, "linekey"]] : [])],
    empty: "",
  });
}

/** `named` says which kind it is, if there are others. */
function byTitle(kind, named) {
  const row = ({ title, title_id, seconds, speed, last_day, cover }) => h("li", {}, h("a", { class: "share", href: `/shelf?title=${title_id}` }, thumb({ cover, activity_id: kind.activity_id }),
    h("span", { class: "what" }, h("b", inJapanese(title), title),
      h("span", { class: "sub" }, `Read for ${length(seconds)}, last on ${dayShort(last_day)}`)),
    h("span", { class: "len" }, num(speed))));
  const list = (titles) => h("ul", { class: "shares one" }, titles.map(row));
  const more = kind.titles.slice(FEW);
  return h("section", { class: "panel", id: "speed-titles" }, h("h2", {}, "Speed by Title"),
    h("p", { class: "sub" }, `${named ? `${kind.activity}: characters` : "Characters"} an hour.`),
    list(kind.titles.slice(0, FEW)),
    more.length > 0 && h("details", { id: "speed-more" }, h("summary", {}, `${num(more.length)} More`), list(more)));
}

function byHour(kind) {
  const two = (hour) => `${String(hour % 24).padStart(2, "0")}:00`;
  const [first, last] = [kind.hours[0].hour, kind.hours.at(-1).hour];
  // Every hour from the first to the last, also over midnight.
  const rows = Array.from({ length: ((last - first + 24) % 24) + 1 }, (_, i) => {
    const hour = (first + i) % 24;
    return { name: `${two(hour)} – ${two(hour + 1)}`, tick: two(hour), place: i, ...kind.hours.find((found) => found.hour === hour) };
  });
  return chart({
    id: "speed-hours",
    title: "Speed by Hour of the Day",
    sub: "Characters an hour.",
    rows,
    value: (row) => row.speed ?? null,
    axis: thousands,
    tell: (row) => row.speed === undefined ? [["", "too little reading for a speed"]] : [["", `${num(row.speed)} characters an hour`], ["Read for", length(row.seconds)]],
    columns: [["Hour", (row) => row.name], ["Characters an Hour", (row) => num(row.speed)], ["Read For", (row) => length(row.seconds)]],
    steps: [1, 2, 3, 4, 6, 8],
  });
}

/** Nothing at all for a period without a single speed. */
export function speedCards(answer, { kind: asked, choose, ...shared }) {
  const kinds = answer.kinds.filter((kind) => kind.rows.some((row) => row.speed !== null));
  const kind = kinds.find((kind) => kind.activity_id === asked) ?? kinds[0];
  if (!kind) return [];
  const cards = [kind.hours.length > 0 && byHour(kind), kind.titles.length > 0 && byTitle(kind, kinds.length > 1)].filter(Boolean);
  const control = kinds.length > 1 && h("select", { id: "speed-kind", "aria-label": "Kind of reading", onchange: (event) => choose(event.target.value) },
    kinds.map(({ activity, activity_id }) => h("option", { value: activity_id, selected: activity_id === kind.activity_id }, activity)));
  return [
    overTime(answer, kind, { ...shared, control }),
    cards.length > 1 ? h("div", { class: "beside" }, cards) : cards,
  ];
}
