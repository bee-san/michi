// The pictures on the cards of Wrapped. Each is worked out once, as a list of
// plain shapes, and then drawn as SVG on the page or on a canvas for a picture to
// share. So what is saved is what was seen.
//
// A shape is { box: [x, y, width, height], round, fill }, { text, at: [x, y],
// size, fill, anchor, bold, wide }, a box with a `picture`, or an `icon` of so many
// pixels in `size`. A fill is "ink", "soft", "faint" or "paper". `i` is its turn when a card comes up.

import { ICONS, dayShort, length, monthShort, num, store, svg } from "./kit.js";
import { letters } from "./letters.js";

const NARROW = 0.28;
const LABEL = 16;

const largest = (values) => values.reduce((best, value, i) => (value > values[best] ? i : best), 0);

/* ---------- Bars ---------- */

const nameOf = (by, from) => (by === "year" ? from.slice(0, 4) : by === "month" ? `${monthShort(from)} ${from.slice(0, 4)}` : dayShort(from).replaceAll("\u00a0", " "));

/** Bars from one line up, the largest in ink, with the names of the ends and of
 * the largest below them. `plates` makes each a stack of cards. */
function bars(values, names, w, h, { plates = false } = {}) {
  const n = values.length;
  const floor = h - LABEL * 1.9;
  const step = Math.min(w / n, 110);
  const gap = step * (n > 40 ? 0.16 : NARROW);
  const left = (w - step * n) / 2;
  const best = largest(values);
  const most = Math.max(values[best], 1);
  const shapes = [];
  values.forEach((value, i) => {
    const x = left + i * step + gap / 2;
    const wide = step - gap;
    const fill = i === best && value > 0 ? "ink" : "soft";
    const tall = (value / most) * floor;
    if (!value) shapes.push({ box: [x, floor - 3, wide, 3], round: 1.5, fill: "faint", i });
    else if (plates) {
      const one = 11;
      for (let k = 0; k < Math.max(1, Math.round(tall / one)); k++) shapes.push({ box: [x, floor - (k + 1) * one + 3, wide, one - 3], round: 3, fill, i });
    } else shapes.push({ box: [x, floor - Math.max(tall, 4), wide, Math.max(tall, 4)], round: Math.min(wide / 4, 8), fill, i });
  });
  // The largest has its name first. Those of the ends are there if they have room.
  const middle = (i) => left + (i + 0.5) * step;
  const taken = [];
  for (const i of [best, 0, n - 1]) {
    const wide = names[i].length * LABEL * 0.62;
    const x = Math.min(Math.max(middle(i), wide / 2), w - wide / 2);
    if (taken.some(([other, its]) => Math.abs(other - x) < (its + wide) / 2 + 12)) continue;
    taken.push([x, wide]);
    shapes.push({ text: names[i], at: [x, h - 6], size: LABEL, fill: "ink", anchor: "middle", bold: i === best });
  }
  return shapes;
}

/** Months of one year are named without it, since the card says it. */
const namesOf = ({ rows, by }) => {
  const one = by === "month" && new Set(rows.map((row) => row.from.slice(0, 4))).size === 1;
  return rows.map(({ from }) => (one ? monthShort(from) : nameOf(by, from)));
};
const rowBars = (card, w, h, options) => bars(card.rows.map((row) => row.value), namesOf(card), w, h, options);

/* ---------- Things in rows ---------- */

/** The largest cell with which so many fit, and how many go in a row. `shape` is
 * the height of one next to its width. */
function fit(count, w, h, { shape = 1, most = 96, least = 1 } = {}) {
  let best = { size: 0, across: 1 };
  for (let across = 1; across <= Math.max(count, 1); across++) {
    const size = Math.min(w / across, h / (Math.ceil(count / across) * shape), most);
    if (size > best.size) best = { size, across };
  }
  if (best.size >= least) return { ...best, shown: count };
  const across = Math.max(1, Math.floor(w / least));
  return { size: w / across, across, shown: across * Math.max(1, Math.floor(h / ((w / across) * shape))) };
}

function rowsOf(count, w, h, options, draw) {
  const { size, across, shown } = fit(count, w, h, options);
  const shape = options.shape ?? 1;
  const lines = Math.ceil(Math.min(count, shown) / across);
  const top = (h - lines * size * shape) / 2;
  const left = (w - Math.min(across, count) * size) / 2;
  return Array.from({ length: Math.min(count, shown) }, (_, i) => draw(i, left + (i % across) * size, top + Math.floor(i / across) * size * shape, size)).flat();
}

/** Each kanji they learned. */
const kanji = ({ kanji }, w, h) => {
  const signs = [...kanji];
  return rowsOf(signs.length, w, h, { most: 120, least: 17 }, (i, x, y, size) => ({ text: signs[i], at: [x + size / 2, y + size * 0.79], size: size * 0.8, fill: "ink", anchor: "middle", wide: true, i }));
};

/** A dot for each day in a row. */
const streak = ({ streak }, w, h) => rowsOf(streak.days, w, h, { most: 92 }, (i, x, y, size) => {
  const dot = size * 0.72;
  return { box: [x + (size - dot) / 2, y + (size - dot) / 2, dot, dot], round: dot / 2, fill: i === streak.days - 1 ? "ink" : "soft", i };
});

/** Books on boards, one for each novel's worth of characters. Each board is full,
 * unless there are only a few books. */
function novels(count, w, h) {
  const all = Math.min(count, 240);
  // No two next to each other are alike, and they are the same each time.
  const thick = (i) => 0.13 + ((i * 7) % 5) * 0.016;
  const high = (i) => 0.76 + ((i * 11) % 7) * 0.033;
  const gap = 3;
  for (let boards = 1; ; boards++) {
    const tall = Math.min(h / boards, 250);
    const each = Math.ceil(all / boards);
    const lines = Array.from({ length: Math.ceil(all / each) }, (_, k) => Array.from({ length: Math.min(each, all - k * each) }, (_, i) => k * each + i));
    const natural = (line) => line.reduce((sum, i) => sum + thick(i) * tall, 0);
    const scale = Math.min(1.5, ...lines.map((line) => (w - gap * (line.length - 1)) / natural(line)));
    if (scale < 0.8 && boards < 14) continue;
    const board = Math.max(...lines.map((line) => natural(line) * scale + gap * (line.length - 1)));
    const [left, top] = [(w - board) / 2, (h - lines.length * tall) / 2];
    return lines.flatMap((line, k) => {
      const floor = top + (k + 1) * tall - 4;
      let x = left;
      return [
        ...line.map((i) => {
          const wide = thick(i) * tall * scale;
          x += wide + gap;
          return { box: [x - wide - gap, floor - high(i) * tall, wide, high(i) * tall], round: 3, fill: i % 6 === 2 ? "ink" : i % 6 === 5 ? "faint" : "soft", i };
        }),
        { box: [left, floor, board, 4], round: 2, fill: "ink" },
      ];
    });
  }
}

/** A text on lines of so many letters. Japanese is twice as wide, and breaks anywhere. */
function lettered(text, most) {
  const parts = text.match(/[\u3000-\u30ff\u3400-\u9fff\uff00-\uffef]|[^\s\u3000-\u30ff\u3400-\u9fff\uff00-\uffef]+|\s+/g) ?? [];
  const wide = (text) => [...text].reduce((sum, sign) => sum + (sign > "\u2e80" ? 1.75 : 1), 0);
  const lines = [""];
  for (const part of parts) wide((lines.at(-1) + part).trimEnd()) > most && lines.at(-1) ? lines.push(part.trimStart()) : (lines[lines.length - 1] += part);
  return lines.filter((line) => line.trim());
}

/** Covers. A title without one has the drawn one of the shelf, and one that stays
 * unsaid is a closed book. */
function books(titles, w, h, named) {
  return rowsOf(titles.length, w, h, { shape: 1.45, most: titles.some((title) => named && title.cover) ? 400 : 260 }, (i, x, y, size) => {
    const [wide, tall] = [size * 0.9, size * 1.33];
    const [left, top] = [x + (size - wide) / 2, y + (size * 1.45 - tall) / 2];
    const cover = named && titles[i].cover;
    if (cover) {
      // Whole, whatever its shape, and standing on the same line.
      const scale = Math.min(wide / cover.width, tall / cover.height);
      const [cw, ch] = [cover.width * scale, cover.height * scale];
      return { box: [left + (wide - cw) / 2, top + tall - ch, cw, ch], round: Math.min(10, size / 20), fill: "soft", picture: cover.large, i };
    }
    const round = Math.min(10, size / 20);
    if (named) {
      const letter = Math.max(wide / 9.5, 13);
      const most = Math.floor((wide * 0.84) / (letter * 0.58));
      const lines = lettered(titles[i].title, most).slice(0, Math.floor((tall * 0.7) / (letter * 1.3)));
      const sign = Math.max(wide * 0.17, 14);
      return [
        { box: [left, top, wide, tall], round, fill: "faint", i },
        ...lines.map((text, k) => ({ text, at: [left + wide * 0.08, top + tall * 0.08 + letter * (1 + k * 1.3)], size: letter, fill: "ink", bold: true, i })),
        { icon: store.activity(titles[i].activity_id)?.builtin ?? "other", at: [left + wide * 0.07, top + tall - wide * 0.07 - sign], size: sign, fill: "ink", i },
      ];
    }
    return [
      { box: [left, top, wide, tall], round, fill: "soft", i },
      { box: [left + wide * 0.09, top, wide * 0.035, tall], round: 0, fill: "ink", i },
    ];
  });
}

/* ---------- Days and hours ---------- */

/** Every day of the time, the biggest in ink. A few weeks stand below each
 * other as in a calendar, and more of them next to each other. */
function days({ day, days: { from, seconds } }, w, h) {
  const start = (new Date(`${from}T12:00:00Z`).getUTCDay() + 6) % 7;
  const best = Math.round((Date.parse(day) - Date.parse(from)) / 86400000);
  const weeks = Math.ceil((start + seconds.length) / 7);
  const upright = weeks <= 6;
  // A year in one to four parts below each other, whichever is the largest.
  let [parts, size] = [1, upright ? Math.min(w / 7, h / weeks, 96) : 0];
  for (let k = 1; k <= 4 && !upright; k++) {
    const cell = Math.min(w / Math.ceil(weeks / k), h / (k * 8 - 1), 96);
    if (cell > size + 0.01) [parts, size] = [k, cell];
  }
  const long = Math.ceil(weeks / parts);
  const [wide, tall] = upright ? [7 * size, weeks * size] : [long * size, (parts * 8 - 1) * size];
  const inset = size * 0.09;
  return seconds.map((value, i) => {
    const [week, weekday] = [Math.floor((start + i) / 7), (start + i) % 7];
    const [column, row] = upright ? [weekday, week] : [week % long, Math.floor(week / long) * 8 + weekday];
    const box = (over) => [(w - wide) / 2 + column * size + inset - over, (h - tall) / 2 + row * size + inset - over, size - inset * 2 + over * 2, size - inset * 2 + over * 2];
    // The one that this is about is larger than its place, and lies on the others.
    const it = i === best;
    return { box: box(it && !upright ? size * 0.4 : 0), round: size * (it && !upright ? 0.35 : 0.2), fill: it ? "ink" : value ? "soft" : "faint", i: week, it };
  }).sort((a, b) => a.it - b.it);
}

const hours = ({ hours }, w, h) => bars(hours.map((hour) => hour.seconds), hours.map(({ hour }) => `${String(hour).padStart(2, "0")}:00`), w, h);

/* ---------- Numbers ---------- */

function speeds({ speed: { now, now_name: nowName, before, before_name: beforeName } }, w, h) {
  const size = Math.min(26, w / 15);
  const bar = Math.min(84, h / 5);
  const each = bar + size * 1.9;
  const top = (h - each * 2 - size) / 2;
  // A long name, of days in two years, still leaves room for its number.
  const small = Math.min(size, (w * 0.7) / (Math.max(nowName.length, beforeName.length) * 0.58));
  return [[beforeName, before, "soft"], [nowName, now, "ink"]].flatMap(([name, value, fill], i) => {
    const y = top + i * (each + size);
    return [
      { text: name, at: [0, y + size], size: small, fill: "ink" },
      { text: num(value), at: [w, y + size], size, fill: "ink", anchor: "end", bold: true },
      { box: [0, y + size * 1.6, w * (value / Math.max(now, before)), bar], round: 10, fill, i },
    ];
  });
}

function numbers({ numbers }, w, h) {
  const across = w >= 300 ? 2 : 1;
  const lines = Math.ceil(numbers.length / across);
  const each = Math.min(h / lines, 150);
  const top = (h - each * lines) / 2;
  const longest = Math.max(...numbers.map(({ text }) => text.length), 4);
  const size = Math.min(each * 0.5, (w / across - 14) / (longest * 0.7), 68);
  const small = Math.max(14, Math.min(size * 0.42, 24));
  return numbers.flatMap(({ name, text }, i) => {
    const [x, y] = [(i % across) * (w / across), top + Math.floor(i / across) * each];
    return [
      { text, at: [x, y + size], size, fill: "ink", bold: true, i },
      { text: name, at: [x, y + size + small * 1.45], size: small, fill: "ink", i },
    ];
  });
}

/* ---------- One card ---------- */

/** The shapes of a card on a place this large. Without `named`, no title can be
 * told from them. */
export function art(card, w, h, named = true) {
  switch (card.kind) {
    case "title":
    case "finished": return books(card.titles, w, h, named);
    case "best_day": return days(card, w, h);
    case "characters": return card.novels ? novels(card.novels, w, h) : rowBars(card, w, h);
    case "faster": return speeds(card, w, h);
    case "kanji": return kanji(card, w, h);
    case "cards": return rowBars(card, w, h, { plates: true });
    case "when": return hours(card, w, h);
    case "streak": return streak(card, w, h);
    case "all": return numbers(card, w, h);
    default: return card.rows ? rowBars(card, w, h) : [];
  }
}

/** The same for those who hear it. */
export function told(card) {
  const rows = (say) => card.rows.filter((row) => row.value).map((row) => `${nameOf(card.by, row.from)}: ${say(row.value)}`).join(", ");
  switch (card.kind) {
    case "time": return rows(length);
    case "characters": return card.novels ? `A shelf with ${num(card.novels)} ${card.novels === 1 ? "book" : "books"}` : rows(num);
    case "cards":
    case "words": return rows(num);
    case "title":
    case "finished": return card.titles.map((title) => title.title).join(", ");
    case "best_day": return `${dayShort(card.day)} among the days around it`;
    case "faster": return `${card.speed.before_name}: ${num(card.speed.before)}. ${card.speed.now_name}: ${num(card.speed.now)}`;
    case "kanji": return [...card.kanji].join(" ");
    case "when": return card.hours.filter((hour) => hour.seconds >= 60).map(({ hour, seconds }) => `${hour}:00: ${length(seconds)}`).join(", ");
    case "streak": return `${num(card.streak.days)} days, one after the other`;
    default: return (card.numbers ?? []).map(({ name, text }) => `${name}: ${text}`).join(", ");
  }
}

const DEVICE = "system-ui, \"Hiragino Sans\", \"Yu Gothic UI\", \"Noto Sans CJK JP\", \"Noto Sans JP\", sans-serif";

export const drawn = (shapes, w, h, label) => svg("svg", { viewBox: `0 0 ${w} ${h}`, width: w, height: h, role: "img", "aria-label": label }, shapes.map((shape) => {
  const turn = String(Math.min(shape.i ?? 0, 40));
  const tone = `var(--${shape.fill})`;
  const style = shape.text === undefined ? { "--i": turn, fill: tone } : { "--i": turn, fill: "currentColor", color: tone };
  if (shape.text !== undefined) {
    return svg("text", { x: shape.at[0], y: shape.at[1], "font-size": shape.size, "text-anchor": shape.anchor, class: shape.bold ? "bold" : shape.wide && "kan-of", lang: shape.wide && "ja", style }, shape.text);
  }
  if (shape.icon) return svg("path", { d: ICONS[shape.icon] ?? ICONS.other, transform: `translate(${shape.at.join(" ")}) scale(${shape.size / 24})`, style: { "--i": turn, fill: "none", stroke: tone, "stroke-width": 2, "stroke-linecap": "round", "stroke-linejoin": "round" } });
  const [x, y, width, height] = shape.box;
  if (!shape.picture) return svg("rect", { x, y, width, height, rx: shape.round, style });
  return svg("image", { x, y, width, height, href: shape.picture, preserveAspectRatio: "xMidYMid slice", style: { "--i": turn, "clip-path": `inset(0 round ${shape.round}px)` } });
}));

/* ---------- A picture to share ---------- */

const PICTURE = { width: 1080, height: 1350, edge: 88 };

/** “17 November” stays together. */
export const together = (text) => text.replace(/(\d) (January|February|March|April|May|June|July|August|September|October|November|December)\b/g, "$1\u00a0$2");

/** Lines that fit, broken between words, and between any signs of Japanese. */
function broken(context, text, wide) {
  const parts = text.match(/[\u3000-\u30ff\u3400-\u9fff\uff00-\uffef]|[^ \n\u3000-\u30ff\u3400-\u9fff\uff00-\uffef]+|[ \n]+/g) ?? [];
  const lines = [""];
  for (const part of parts) {
    if (lines.at(-1).trim() && context.measureText((lines.at(-1) + part).trimEnd()).width > wide) lines.push(part.trimStart());
    else lines[lines.length - 1] += part;
  }
  return lines.map((line) => line.trim()).filter(Boolean);
}

/** The largest size at which a text has at most so many lines. */
function sized(context, text, wide, { most, least, lines }) {
  for (let size = most; ; size -= 4) {
    context.font = `800 ${size}px Seed, ${DEVICE}`;
    const found = broken(context, text, wide);
    const fits = found.length <= lines && found.every((line) => context.measureText(line).width <= wide);
    if (fits || size <= least) return { size, lines: found.slice(0, lines) };
  }
}

const loaded = (src) => new Promise((done) => {
  const image = new Image();
  image.onload = () => done(image);
  image.onerror = () => done(null);
  image.src = src;
});

/** Draws a card on a canvas. It never leaves this browser unless they send it. */
export async function paint(canvas, card, { name, colours, named }) {
  const { width, height, edge } = PICTURE;
  const wide = width - edge * 2;
  const { lead: before, big: fact, after } = named || !card.hidden ? card : card.hidden;
  const words = { lead: before, big: together(fact), after: together(after) };
  // A canvas doesn't wait for a font by itself.
  letters(words.big);
  await Promise.all([document.fonts.load("800 40px Seed", words.big), document.fonts.load("400 40px Seed", words.after)]).catch(() => {});
  Object.assign(canvas, { width, height });
  const context = canvas.getContext("2d");
  const big = sized(context, words.big, wide, { most: 176, least: 60, lines: 3 });

  // From the top: the time, the words, the picture, and Michi's name at the foot.
  let y = edge + 34;
  const text = [{ text: name, size: 34, bold: true, y }];
  // The last card has the time as its first words already.
  const lead = card.kind === "all" ? "" : words.lead;
  y += lead ? 100 : 40;
  if (lead) text.push({ text: lead, size: 50, y });
  y += 26;
  for (const line of big.lines) {
    y += big.size * 1.08;
    text.push({ text: line, size: big.size, bold: true, y });
  }
  context.font = `400 44px Seed, ${DEVICE}`;
  y += 40;
  for (const line of broken(context, words.after, wide)) {
    y += 58;
    text.push({ text: line, size: 44, y });
  }
  const foot = height - edge;
  const top = y + 64;
  // Drawn as for a small screen and then made larger, so that its labels are too.
  const scale = 1.9;
  const shapes = art(card, wide / scale, (foot - 84 - top) / scale, named);
  const sources = shapes.filter((shape) => shape.picture).map((shape) => shape.picture);
  const pictures = new Map(await Promise.all(sources.map(async (source) => [source, await loaded(source)])));

  context.fillStyle = colours.paper;
  context.fillRect(0, 0, width, height);
  context.fillStyle = colours.ink;
  for (const line of [...text, { text: "Michi", size: 34, bold: true, y: foot }]) {
    context.font = `${line.bold ? 800 : 400} ${line.size}px Seed, ${DEVICE}`;
    context.fillText(line.text, edge, line.y);
  }
  context.translate(edge, top);
  context.scale(scale, scale);
  for (const shape of shapes) {
    context.fillStyle = colours[shape.fill];
    if (shape.text !== undefined) {
      context.font = `${shape.bold ? 800 : 400} ${shape.size}px ${shape.wide ? DEVICE : `Seed, ${DEVICE}`}`;
      context.textAlign = shape.anchor === "middle" ? "center" : shape.anchor ?? "start";
      context.fillText(shape.text, ...shape.at);
      continue;
    }
    if (shape.icon) {
      context.save();
      context.translate(...shape.at);
      context.scale(shape.size / 24, shape.size / 24);
      Object.assign(context, { strokeStyle: colours[shape.fill], lineWidth: 2, lineCap: "round", lineJoin: "round" });
      context.stroke(new Path2D(ICONS[shape.icon] ?? ICONS.other));
      context.restore();
      continue;
    }
    const image = pictures.get(shape.picture);
    context.save();
    context.beginPath();
    context.roundRect(...shape.box, Math.max(0, shape.round));
    if (image) {
      context.clip();
      context.drawImage(image, ...shape.box);
    } else context.fill();
    context.restore();
  }
}
