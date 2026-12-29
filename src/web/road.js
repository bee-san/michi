// The road of a title, to scale: a stretch for each sitting, and what still lies
// ahead. It is laid in lines that all run from left to right, like those of a
// page, and each line is the same round amount. So it says something without a
// known length, too.

import { button, clock, count, dayLong, dayShort, h, length, num, short, soon, store } from "./kit.js";
import { pager } from "./parts.js";

const HOUR = 3600;
/** Round amounts for one line. */
const TIMES = [0.25, 0.5, 1, 2, 5, 10, 20, 25, 50, 100, 200, 500, 1000, 2000].map((hours) => hours * HOUR);
const CHARACTERS = [2, 3, 4, 5, 6, 7].flatMap((power) => [1, 2, 2.5, 5].map((n) => n * 10 ** power));
const MOST_LINES = 8;
/** Rows of the table that are there at once, and that follow at a time. */
const FIRST_ROWS = 40;
const MORE_ROWS = 160;
/** “1.25m”: a stone says exactly where it stands. */
const stone = (n) => short(n, 2);

/** What was read or tapped last, and whether the road is a table. Both stay when
 * the page is drawn again. */
let kept = null;
let asTable = false;

/** Listening and watching have only their time; a novel is as long as its text. */
const counts = (title) => title.characters > 0 && !["watching", "listening"].includes(store.activity(title.activity_id)?.builtin);

/** `sessions` are all of them, the newest first. `more` is how many the server left out. */
export function road(title, sessions, more = 0) {
  const inCharacters = counts(title);
  const size = inCharacters ? (one) => one.characters : (one) => one.counted;
  let walked = 0;
  const sittings = sessions.toReversed().filter((one) => size(one) > 0).map((one) => ({ ...one, from: walked, to: (walked += size(one)) }));
  if (!sittings.length) return null;
  const over = ["finished", "dropped"].includes(title.status);
  const known = inCharacters && title.length !== null && !over;
  const whole = known ? Math.max(title.length, walked) : walked;
  // Three sittings don't need eight lines.
  const lines = known ? MOST_LINES : Math.min(MOST_LINES, Math.ceil(sittings.length / 3));
  const steps = inCharacters ? CHARACTERS : TIMES;
  const step = steps.find((step) => whole / step <= lines) ?? whole;
  const amount = inCharacters ? (n) => stone(n) : (n) => (n ? length(n) : "0 h");

  const pieces = sittings.map(() => []);
  const part = (kind, from, to, line) => h("i", { class: kind, style: { left: `${((from - line * step) / step) * 100}%`, width: `${((to - from) / step) * 100}%` } });
  const lanes = Array.from({ length: Math.ceil(whole / step) }, (_, line) => {
    const [first, last] = [line * step, Math.min(whole, (line + 1) * step)];
    const lane = h("div", { class: "mile" }, last > walked && part("ahead", Math.max(first, walked), last, line));
    sittings.forEach((one, i) => {
      const [from, to] = [Math.max(first, one.from), Math.min(last, one.to)];
      if (to <= from) return;
      const piece = part(`${one.day === store.today.day ? "today" : "walked"} ${to - from > step * 0.02 ? "cut" : ""}`, from, to, line);
      pieces[i].push(piece);
      lane.append(piece);
    });
    return h("div", { class: "leg" }, h("span", { class: "stone" }, amount(first)), lane);
  });

  let at = sittings.findIndex((one) => one.id === kept);
  if (at < 0) at = sittings.length - 1;
  let pointer = null;
  let marked = [];
  const numbers = (one) => [length(one.counted), one.characters > 0 && count(one.characters, "character", "characters")].filter(Boolean).join(", ");
  const says = (one) => `${dayLong(one.day)}, ${clock(one.start)}: ${numbers(one)}`;
  const told = h("span", { id: "sitting" });
  const lay = h("div", { class: "legs", id: "sittings", role: "slider", tabindex: 0, "aria-label": "Each sitting", "aria-valuemin": 0, "aria-valuemax": sittings.length - 1, "aria-describedby": "road-help" }, lanes);
  function read() {
    const shown = pointer ?? at;
    for (const piece of marked) piece.classList.remove("on");
    marked = pieces[shown];
    for (const piece of marked) piece.classList.add("on");
    told.textContent = says(sittings[shown]).replace(/(\d) (?=(h|min|s)\b)/g, "$1\u00a0");
    lay.setAttribute("aria-valuenow", at);
    lay.setAttribute("aria-valuetext", says(sittings[at]));
  }
  const move = (to) => {
    at = Math.max(0, Math.min(sittings.length - 1, to));
    kept = at === sittings.length - 1 ? null : sittings[at].id;
    pointer = null;
    read();
  };
  /** The nearest sitting on the line under the pointer: some are a pixel wide. */
  const under = (event) => {
    const line = lanes.findIndex((line) => event.clientY < line.getBoundingClientRect().bottom + 4);
    if (line < 0) return null;
    const box = lanes[line].lastElementChild.getBoundingClientRect();
    const place = (line + Math.min(1, Math.max(0, (event.clientX - box.left) / box.width))) * step;
    const found = sittings.findIndex((one) => place < one.to);
    return found < 0 ? (place < walked + step * 0.05 ? sittings.length - 1 : null) : found;
  };
  const on = {
    pointermove: (event) => ((pointer = under(event)), read()),
    pointerleave: () => ((pointer = null), read()),
    click: (event) => move(under(event) ?? at),
    keydown(event) {
      const to = { ArrowLeft: at - 1, ArrowDown: at - 1, ArrowRight: at + 1, ArrowUp: at + 1, PageDown: at - 10, PageUp: at + 10, Home: 0, End: sittings.length - 1 }[event.key];
      if (to === undefined) return;
      event.preventDefault();
      move(to);
    },
  };
  for (const [name, act] of Object.entries(on)) lay.addEventListener(name, act);
  read();
  const go = (by) => () => {
    move(at + by);
    document.getElementById("heard").textContent = says(sittings[at]);
  };

  const row = (one) => h("tr", {}, h("th", { scope: "row" }, `${dayShort(one.day)}, ${clock(one.start)}`), h("td", {}, length(one.counted)),
    inCharacters && h("td", {}, num(one.characters)), h("td", {}, inCharacters ? num(one.to) : length(one.to)));
  /** Hundreds of rows take a phone a while. After a press, the ones to be seen come first. */
  const table = (pressed) => {
    const newest = sittings.toReversed();
    const body = h("tbody", {}, newest.splice(0, pressed ? FIRST_ROWS : newest.length).map(row));
    const rest = () => {
      if (!newest.length || (pressed && !asTable)) return;
      body.append(...newest.splice(0, MORE_ROWS).map(row));
      soon(rest);
    };
    if (newest.length) soon(rest);
    return h("div", { class: "tablewrap", tabindex: 0, role: "region", "aria-label": "Table: each sitting" },
    h("table", {}, h("thead", {}, h("tr", {}, ["Day", "Time", inCharacters && "Characters", "In All"].filter(Boolean).map((name) => h("th", { scope: "col" }, name)))),
      body));
  };
  const place = h("div", { class: "laid" });
  const flip = h("div", {});
  const draw = (pressed) => {
    flip.replaceChildren(button(asTable ? "Show Road" : "Show Table", asTable ? "ruler" : "table", () => {
      asTable = !asTable;
      draw(true);
      document.getElementById("road-flip").focus();
    }, { id: "road-flip" }));
    place.replaceChildren(...(asTable ? [table(pressed)] : [lay,
      h("div", { class: "told" }, pager("Sitting", ["Previous sitting", go(-1), { id: "sitting-before" }], ["Next sitting", go(1), { id: "sitting-after" }]), told)]));
  };
  draw();
  const today = sittings.some((one) => one.day === store.today.day);
  return h("section", { class: "panel road-of", id: "road", "aria-labelledby": "road-head" },
    h("div", { class: "mhead" }, h("h2", { id: "road-head" }, title.status === "finished" ? "The Whole Road" : "The Road So Far"), flip),
    place,
    h("p", { class: "sub", id: "road-help" }, `Each stretch is a sitting, and each line is ${inCharacters ? `${num(step)} characters` : length(step)}.`,
      today && " The one in the other colour is today.",
      known && walked < whole && " The pale part is still ahead.",
      more > 0 && ` The first ${count(more, "sitting isn’t", "sittings aren’t")} on it.`,
      matchMedia("(hover: hover)").matches ? " Point at one, or use the arrow keys, to read it." : " Tap one to read it."));
}
