// Squares in seven rows, each as strong as what it stands for: the days of a
// year, or the hours of a week. They are read one at a time, with the pointer,
// a finger, the keys or the arrows below.

import { h, icon, svg } from "./kit.js";
import { pager } from "./parts.js";

const STEP = 14;
const SIDE = 11.8;

/** 0 for nothing, and then 1 to 4. `steps` are where the last three begin. */
export const shadeIn = (steps) => (value) => (value > 0 ? 1 + steps.filter((step) => value >= step).length : 0);

/** What the shades mean. “from 1 h” is short, and says as much as “1 h – 1 h 59 min”. */
export const inWords = (steps, write) => ["none", `under ${write(steps[0])}`, `from ${write(steps[0])}`, `from ${write(steps[1])}`, `${write(steps[2])} or more`];

/** For those who hear the page. */
export const say = (text) => (document.getElementById("heard").textContent = text);

const place = (element, places) => Object.entries(places).forEach(([name, value]) => element.setAttribute(name, value));

/** Where each picture was left, so that it stays there when it is drawn again. */
const kept = new Map();

/** What the shades mean: the words for none and for each of the four, and for
 * the dot if there is one. */
export const shades = (words, dot, more) => {
  const key = (name, text) => h("li", {}, h("i", { class: name, "aria-hidden": "true" }), text);
  return h("ul", { class: "shades" }, words.map((text, n) => key(`s${n}`, text)), dot && key("s4 dotted", dot), more && key("ahead", more));
};

/**
 * - `rows`: what the squares stand for, in the order the arrows go.
 * - `key(row)`: what tells it from the others, also after it is drawn again.
 * - `blocks`: the pictures, one below the other: `{ from, to, lead, names, ahead }`.
 *   The rows `from` up to `to`, the first one `lead` places down. `names` are
 *   `[column, text]` above it, and `ahead` is how many places are still to come.
 * - `across`: the rows go from left to right, 24 to a line, and not down.
 * - `lines`: the names next to the seven lines, where there is room for all.
 * - `shade(row)`, `dotted(row)`, `says(row)`.
 * - `start`: the row it opens on.
 * - `unit`: what the arrows turn, as `[word, before, after]`, with `ids` for them.
 * - `link(row)`: `[address, name]` of a button that opens it, called `opens`.
 *   With `press`, a click opens it at once. A finger can't point at a square
 *   first, so its second tap does.
 */
export function squares({ id, name, help, rows, key, blocks, across, shade, dotted = () => false, says, start, unit, ids, link, opens, press, legend, lines = ["Mon", "", "Wed", "", "Fri", "", "Sun"] }) {
  const here = svg("rect", { class: "here", width: SIDE + 1, height: SIDE + 1, rx: 2.8 });
  const pictures = blocks.map(({ from, to, lead = 0, names, ahead = 0 }) => {
    const columns = across ? 24 : Math.ceil((lead + to - from + ahead) / 7);
    const at = (i) => (across ? [(i % 24) * STEP + 1.1, Math.floor(i / 24) * STEP + 1.1] : [Math.floor((lead + i) / 7) * STEP + 1.1, ((lead + i) % 7) * STEP + 1.1]);
    const index = (x, y) => (across ? y * 24 + x : x * 7 + y - lead);
    const picture = svg("svg", { viewBox: `0 0 ${columns * STEP} ${7 * STEP}`, "aria-hidden": "true" }, rows.slice(from, to).map((row, i) => {
      const [x, y] = at(i);
      return [svg("rect", { class: `s${shade(row)}`, x, y, width: SIDE, height: SIDE, rx: 2.4 }),
        dotted(row) && svg("circle", { class: `reached on${shade(row)}`, cx: x + SIDE / 2, cy: y + SIDE / 2, r: 2 })];
    }), Array.from({ length: ahead }, (_, i) => {
      const [x, y] = at(to - from + i);
      return svg("circle", { class: "ahead", cx: x + SIDE / 2, cy: y + SIDE / 2, r: 1.3 });
    }));
    return {
      nodes: [
        h("div", { class: "month-names", "aria-hidden": "true" }, names.map(([column, text]) => h("span", { style: { left: `${(column / columns) * 100}%` } }, text))),
        h("div", { class: "weekdays", "aria-hidden": "true" }, lines.map((name) => h("span", {}, name))),
        picture,
      ],
      has: (i) => i >= from && i < to,
      mark(i) {
        const [x, y] = at(i - from);
        place(here, { x: x - 0.5, y: y - 0.5 });
        if (here.parentElement !== picture) picture.append(here);
      },
      under(event) {
        const box = picture.getBoundingClientRect();
        const [x, y] = [((event.clientX - box.left) / box.width) * columns, ((event.clientY - box.top) / box.height) * 7].map(Math.floor);
        const i = from + index(x, y);
        return x >= 0 && x < columns && y >= 0 && y < 7 && i >= from && i < to ? i : null;
      },
    };
  });
  const under = (event) => pictures.map((picture) => picture.under(event)).find((i) => i !== null) ?? null;

  // The row the keys are on, and the one under the pointer.
  const chosen = rows.findIndex((row) => key(row) === kept.get(id));
  let at = chosen < 0 ? start : chosen;
  let pointer = null;
  const told = h("span", { class: "said" });
  const open = link && h("a", { class: "btn", id: ids.open }, opens, icon("right"));
  const grid = h("div", { class: "days", id, role: "slider", tabindex: 0, "aria-label": name, "aria-valuemin": 0, "aria-valuemax": rows.length - 1, "aria-describedby": `${id}-help` }, pictures.map(({ nodes }) => nodes));
  function read() {
    const row = rows[pointer ?? at];
    pictures.find((picture) => picture.has(pointer ?? at)).mark(pointer ?? at);
    told.textContent = says(row).replace(/(\d) (?=(h|min|s)\b)/g, "$1\u00a0");
    if (open) {
      const [address, name] = link(row);
      open.setAttribute("href", address);
      open.setAttribute("aria-label", name);
    }
    grid.setAttribute("aria-valuenow", at);
    grid.setAttribute("aria-valuetext", says(rows[at]));
  }
  const move = (to) => {
    at = Math.max(0, Math.min(rows.length - 1, to));
    at === start ? kept.delete(id) : kept.set(id, key(rows[at]));
    pointer = null;
    read();
  };
  const steps = across ? { ArrowUp: -24, ArrowDown: 24, PageUp: -24, PageDown: 24 } : { ArrowUp: -7, ArrowDown: 7, PageUp: -28, PageDown: 28 };
  const on = {
    pointermove: (event) => ((pointer = under(event)), read()),
    pointerleave: () => ((pointer = null), read()),
    // Stays on it, so that the way to the button below doesn't change it.
    click(event) {
      const to = under(event);
      const again = to === at;
      move(to ?? at);
      if (press && to !== null && (again || matchMedia("(hover: hover)").matches)) open.click();
    },
    keydown(event) {
      const to = { ArrowLeft: at - 1, ArrowRight: at + 1, Home: 0, End: rows.length - 1 }[event.key] ?? (event.key in steps ? at + steps[event.key] : undefined);
      if (event.key === "Enter" && open) open.click();
      else if (to === undefined) return;
      else move(to);
      event.preventDefault();
    },
  };
  for (const [name, act] of Object.entries(on)) grid.addEventListener(name, act);
  read();

  const step = (by) => () => (move(at + by), say(says(rows[at])));
  const [word, before, after] = unit;
  return [
    grid,
    h("div", { class: "picked" }, pager(word, [before, step(-1), { id: ids.before }], [after, step(1), { id: ids.after }]), told, legend, open),
    h("p", { class: "vh", id: `${id}-help` }, help),
  ];
}

/* ---------- Days ---------- */

/** Monday is 0. */
const weekdayOf = (day) => (new Date(`${day}T12:00:00Z`).getUTCDay() + 6) % 7;

/** Days in a row as one picture: a column for each week, with the names of the
 * months above. `dayOf(row)` is its day, `monthOf` writes a month. */
export function weeksOf(rows, { from = 0, to = rows.length, ahead = 0, dayOf, monthOf }) {
  const lead = weekdayOf(dayOf(rows[from]));
  const names = rows.slice(from, to).flatMap((row, i) => (i === 0 || dayOf(row).endsWith("-01") ? [[Math.floor((lead + i) / 7), monthOf(dayOf(row))]] : []));
  return { from, to, lead, names, ahead };
}
