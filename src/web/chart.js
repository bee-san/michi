// One chart: bars, or a line. It can be read with the pointer, a finger or the
// arrow keys, zoomed into by dragging, and turned into a table.

import { button, h, span, svg } from "./kit.js";
import { mid, swatch } from "./parts.js";

/** From here on a bar is wide enough for the pattern of its colour. */
const WEAVES = 9;

/** How to zoom, below the first chart that can. On a phone there are no keys. */
export const zoomHelp = () => h("p", { class: "sub", id: "chart-help" }, matchMedia("(hover: hover)").matches
  ? "Drag across a chart to zoom in. With the keyboard, read it with the arrow keys, hold Shift to choose a stretch, press Enter to zoom in, and Escape to zoom out."
  : "Tap a chart to read it, and drag across it to zoom in.");

/** The charts that are shown as a table. It stays so on the next range. */
const asTable = new Set();

/** How each chart is drawn for its width. All widths are read before the first is drawn, as
 * the browser would else lay out the page again for each chart. */
const lays = new WeakMap();
const sized = new ResizeObserver((entries) => {
  const plots = entries.map(({ target }) => [target, target.clientWidth]);
  for (const [plot, width] of plots) lays.get(plot)(width);
});

/** Round steps for an axis: up to four of them, from 0 or, for dots, from near
 * the lowest value. `sizes` are the steps to choose from; without them, 1, 2, 5, 10, … */
function scale(low, high, sizes) {
  const range = Math.max(high - low, 1);
  const round = () => {
    const power = 10 ** Math.floor(Math.log10(range / 4));
    return Math.max(1, [1, 2, 5, 10].map((n) => n * power).find((step) => range / step <= 4));
  };
  const step = sizes?.find((size) => range / size <= 4) ?? (sizes ? Math.ceil(range / 4 / sizes.at(-1)) * sizes.at(-1) : round());
  const bottom = Math.floor(low / step) * step;
  const top = Math.max(Math.ceil(high / step), Math.floor(low / step) + 1) * step;
  return { bottom, top, ticks: Array.from({ length: Math.round((top - bottom) / step) + 1 }, (_, i) => bottom + i * step) };
}

/**
 * - `rows`: `{ name, tick, place }` and whatever `value` reads. `place` counts
 *   on evenly, and labels stand where it can be divided by the step.
 * - `value(row)`: its height, or null for none.
 * - `parts(row)`: `[slot, value]` for each part of a stack, in one of the eight
 *   colours. Without it, one part.
 * - `now(row)`: whether it is today. That bar is gold, or has a gold foot if it
 *   has parts. Only for days: a week is not today.
 * - `figures`: the numbers it comes to, as for `mid`, and `words` after them.
 * - `control`: something to choose, next to the button for the table.
 * - `below`: what the colours mean, in place of a legend.
 * - `trend(row)`: the height of a line through it all, or null. The values
 *   are then dots.
 * - `target(row)`: the height of the goal, or null.
 * - `event(row)`: whether something happened in it that explains a fall or a
 *   jump, and `eventName`: what. It gets a line from top to bottom.
 * - `news`: one good sentence below the title.
 * - `tell(row)`: lines for the readout, as `[name, value, slot]`.
 * - `columns`: `[name, (row) => text]` for the table. The last row comes
 *   first there, unless they stand `inOrder`.
 * - `picture()`: what is drawn in place of bars or a line. What there is to
 *   choose then stays, even if this choice has nothing to show.
 * - `zoom(first, last)`: draws only these rows. `unzoom`: back again.
 */
export function chart({ id, title, figures, words, sub, line, news, rows, value, parts, now = () => false, trend, target = () => null, event = () => false, eventName, sizes, axis, tell, columns, legend, control, below, empty, steps, height = 180, zoom, unzoom, picture, inOrder }) {
  const values = rows.map(value);
  const some = values.some((value) => value > 0);
  const names = values.flatMap((value, i) => (value === null ? [] : [i]));
  const box = h("section", { class: "panel chart", id });

  function draw() {
    const table = asTable.has(id);
    const flip = button(table ? "Show Chart" : "Show Table", table ? "charts" : "table", () => {
      table ? asTable.delete(id) : asTable.add(id);
      draw();
      document.getElementById(`${id}-flip`).focus();
    }, { id: `${id}-flip`, "aria-label": `${table ? "Show chart" : "Show table"}: ${title}` });
    box.replaceChildren(
      h("div", { class: "chart-head" }, h("div", {}, h("h2", {}, title), some && figures && mid(figures, words && h("span", {}, words)), some && sub && h("p", { class: "sub" }, sub), some && news && h("p", { class: "ok" }, news)),
        (some || picture) && h("div", { class: "ways" }, control, some && flip)),
      ...(!some ? [h("p", { class: "empty" }, empty)] : table ? [asRows()] : picture ? picture() : asPicture()),
      ...(some && below ? [below].flat() : []));
  }

  const asRows = () => h("div", { class: "tablewrap", tabindex: 0, role: "region", "aria-label": `Table: ${title}` },
    h("table", {}, h("thead", {}, h("tr", {}, columns.map(([name]) => h("th", { scope: "col" }, name)))),
      h("tbody", {}, (inOrder ? names : names.toReversed()).map((i) => h("tr", {}, columns.map(([, of], k) => h(k ? "td" : "th", k ? {} : { scope: "row" }, of(rows[i], rows[i - 1]))))))));

  function asPicture() {
    const present = [...names.map((i) => values[i]), ...rows.map((row) => trend?.(row) ?? null).filter((value) => value !== null)];
    const highest = Math.max(...present, ...rows.map((row) => target(row) ?? 0));
    const lowest = Math.min(...present);
    // Bars and lines start at 0: from 658 to 661, a line would else look as if
    // there was nothing before. Dots keep a quarter of room, so that small
    // differences look small.
    const { bottom, top, ticks } = scale(trend && lowest > highest * 0.4 ? Math.min(lowest, highest * 0.75) : 0, highest, sizes);
    const y = (value) => height - ((value - bottom) / (top - bottom)) * height;
    let width = 0;
    const x = (i) => ((i + 0.5) / rows.length) * width;
    /** The row under the pointer, the one the keys are on, and where a
     * selection began, with either. */
    let pointer = null;
    let at = names.at(-1);
    let from = null;
    let dragging = false;

    const picture = svg("svg", { "aria-hidden": "true", height });
    const mark = svg("rect", { class: "mark", y: 0, height });
    const readout = h("div", { class: "tip", hidden: true });
    const labels = h("div", { class: "ticks", "aria-hidden": "true" });
    const plot = h("div", {
      class: `plot ${zoom ? "zooms" : ""}`,
      id: `${id}-plot`,
      style: { height: `${height}px` },
      role: "slider",
      tabindex: 0,
      "aria-label": title,
      "aria-valuemin": 0,
      "aria-valuemax": rows.length - 1,
      "aria-describedby": zoom && "chart-help",
    }, picture, readout);

    // Where nothing is drawn, there is nothing to explain.
    const marked = rows.map((row, i) => values[i] !== null && event(row));
    const told = (row) => [...tell(row), ...(marked[rows.indexOf(row)] ? [["", eventName]] : [])];
    const text = (row) => `${row.name}: ${told(row).map(([name, value]) => (name ? `${name} ${value}` : value)).join(", ")}`;
    const shown = () => pointer ?? (document.activeElement === plot ? at : null);

    /** Draws what moves: the mark, the readout, and what a screen reader says. */
    function read() {
      const i = shown();
      const first = from === null ? i : Math.min(from, i ?? from);
      const last = from === null ? i : Math.max(from, i ?? from);
      const band = width / rows.length;
      const chosen = from !== null && first !== last;
      mark.toggleAttribute("hidden", i === null);
      mark.setAttribute("x", (first ?? 0) * band);
      mark.setAttribute("width", ((last ?? 0) - (first ?? 0) + 1) * band);
      mark.classList.toggle("chosen", chosen);
      plot.setAttribute("aria-valuenow", at);
      plot.setAttribute("aria-valuetext", chosen ? span(rows[first].from, rows[last].to) : text(rows[at]));
      readout.hidden = i === null;
      if (i === null) return;
      const lines = ([name, value, colour]) =>
        h("p", {}, colour !== undefined && swatch(colour), h("span", {}, name), h("strong", {}, value));
      readout.replaceChildren(
        h("b", {}, chosen ? span(rows[first].from, rows[last].to) : rows[i].name),
        ...(chosen ? [] : told(rows[i]).map(lines)));
      // On the side with more room, and never over the edge.
      const size = readout.offsetWidth;
      const left = x(i) > width / 2 ? x(i) - size - band / 2 - 8 : x(i) + band / 2 + 8;
      readout.style.left = `${Math.max(0, Math.min(left, width - size))}px`;
    }

    function lay(wide) {
      width = wide;
      if (!width) return;
      const band = width / rows.length;
      const thick = Math.min(band * (band < 8 ? 0.86 : 0.7), 46);
      picture.setAttribute("width", width);
      const drawing = [mark];
      for (const tick of ticks) drawing.push(svg("line", { class: "rule", x1: 0, x2: width, y1: y(tick), y2: y(tick) }));
      marked.forEach((there, i) => there && drawing.push(svg("line", { class: "event", x1: x(i), x2: x(i), y1: 0, y2: height })));
      if (line) {
        const points = names.map((i) => `${x(i).toFixed(1)} ${y(values[i]).toFixed(1)}`);
        const ends = [x(names[0]), x(names.at(-1))];
        drawing.push(
          svg("path", { class: "area", d: `M${ends[0]} ${height}L${points.join("L")}L${ends[1]} ${height}Z` }),
          svg("path", { class: "line", d: `M${points.join("L")}` }),
          names.length <= 62 && points.map((point) => svg("circle", { class: "dot", cx: point.split(" ")[0], cy: point.split(" ")[1], r: names.length <= 31 ? 3 : 2 })));
      } else if (trend) {
        for (const i of names) drawing.push(svg("circle", { class: "dot faint", cx: x(i), cy: y(values[i]), r: names.length <= 31 ? 4 : 3 }));
        // Where nothing was read for long, the line stops and starts again.
        const path = rows.map((row, i) => (trend(row) === null ? "" : `${i && trend(rows[i - 1]) !== null ? "L" : "M"}${x(i).toFixed(1)} ${y(trend(row)).toFixed(1)}`));
        drawing.push(svg("path", { class: "line", d: path.join("") }));
      } else {
        rows.forEach((row, i) => {
          let floor = 0;
          for (const [slot, part] of parts?.(row) ?? [[null, values[i]]]) {
            if (!part) continue;
            const [high, low] = [y(floor + part), y(floor)];
            // A gap tells two parts apart without their colours.
            const gap = floor > 0 && low - high > 3 ? 1 : 0;
            const place = { x: x(i) - thick / 2, width: thick, y: high, height: Math.max(low - high - gap, 1), rx: Math.min(2, thick / 4) };
            drawing.push(svg("rect", { class: slot === null ? `one ${now(row) ? "now" : ""}` : `c${slot}`, ...place }));
            if (slot && thick >= WEAVES) drawing.push(svg("rect", { ...place, style: { fill: `url(#weave-${slot})` } }));
            floor += part;
          }
          if (parts && now(row)) drawing.push(svg("rect", { class: "foot", x: x(i) - thick / 2, width: thick, y: height + 2, height: 6, rx: 2 }));
        });
      }
      // The goal can change on the way, so it has a piece for each stretch.
      const goals = rows.map(target);
      const goal = goals.flatMap((goal, i) => {
        if (!goal || goals[i - 1] === goal) return [];
        const end = goals.findIndex((other, k) => k > i && other !== goal);
        return [`M${i * band} ${y(goal)}H${(end < 0 ? rows.length : end) * band}`];
      });
      if (goal.length) drawing.push(svg("path", { class: "goal-line", d: goal.join("") }));
      picture.replaceChildren(...drawing.flat().filter(Boolean));

      const room = Math.max(...rows.map((row) => row.tick.length)) * 9 + 12;
      const step = steps.find((step) => band * step >= room) ?? steps.at(-1);
      labels.replaceChildren(...rows.flatMap((row, i) => (row.place % step === 0 && x(i) + room / 2 <= width + 8 ? [h("span", { style: { left: `${x(i)}px` } }, row.tick)] : [])));
      read();
    }

    const rowAt = (event) => {
      const place = plot.getBoundingClientRect();
      return Math.max(0, Math.min(rows.length - 1, Math.floor(((event.clientX - place.left) / place.width) * rows.length)));
    };
    const settle = () => {
      dragging = false;
      from = null;
      plot.removeAttribute("data-dragging");
    };
    const finish = () => {
      const [first, last] = [from ?? at, at].sort((a, b) => a - b);
      settle();
      zoom(rows[first], rows[last]);
    };
    const on = {
      pointermove(event) {
        pointer = rowAt(event);
        read();
      },
      pointerdown(event) {
        if (event.button) return;
        pointer = rowAt(event);
        if (zoom) {
          plot.setPointerCapture(event.pointerId);
          plot.setAttribute("data-dragging", "");
          dragging = true;
          from = pointer;
        }
        read();
      },
      pointerup(event) {
        at = rowAt(event);
        if (dragging && from !== at) return finish();
        settle();
        // A tap leaves the readout up, because a finger can't hover.
        plot.focus({ preventScroll: true });
        read();
      },
      pointercancel() {
        settle();
        pointer = null;
        read();
      },
      pointerleave() {
        if (dragging) return;
        pointer = null;
        read();
      },
      keydown(event) {
        const page = Math.max(1, Math.round(rows.length / 6));
        const to = { ArrowLeft: at - 1, ArrowDown: at - 1, ArrowRight: at + 1, ArrowUp: at + 1, PageDown: at - page, PageUp: at + page, Home: 0, End: rows.length - 1 }[event.key];
        if (event.key === "Enter" && zoom && (from !== null || rows[at].opens)) finish();
        else if (event.key === "Escape" && from !== null) settle();
        else if (event.key === "Escape" && unzoom) unzoom();
        else if (to === undefined) return;
        else {
          if (event.shiftKey && zoom) from ??= at;
          else settle();
          at = Math.max(0, Math.min(rows.length - 1, to));
        }
        event.preventDefault();
        pointer = null;
        read();
      },
      focus: read,
      blur() {
        if (!dragging) settle();
        read();
      },
    };
    for (const [name, act] of Object.entries(on)) plot.addEventListener(name, act);
    lays.set(plot, lay);
    sized.observe(plot);

    const keys = (legend ?? []).map(([name, shape]) => h("li", {}, h("i", { class: shape, "aria-hidden": "true" }), name));
    // A bar of nothing can't be gold, but a foot is always there.
    if (!line && !trend && rows.some((row) => now(row) && (parts || value(row)))) keys.push(h("li", {}, h("i", { class: "nowkey", "aria-hidden": "true" }), "Today"));
    if (marked.some(Boolean)) keys.push(h("li", {}, h("i", { class: "eventkey", "aria-hidden": "true" }), eventName));
    if (rows.some(target)) keys.push(h("li", {}, h("i", { class: "dash", "aria-hidden": "true" }), "Goal"));
    return [
      h("div", { class: "picture" },
        h("div", { class: "axis", "aria-hidden": "true" }, ticks.map((tick) => h("span", { style: { top: `${y(tick)}px` } }, axis(tick)))),
        h("div", { class: "plot-side" }, plot, labels)),
      ...(keys.length ? [h("ul", { class: "legend" }, keys)] : []),
    ];
  }

  draw();
  return box;
}
