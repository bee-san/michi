// Checks the pages in a real browser, against the made-up log of
// examples/demo.rs. Needs Node 22 or later and a Chromium.
//
//     cargo build --example demo
//     node scripts/ui-check.mjs [--shots FOLDER]
//     node scripts/ui-check.mjs --live https://michi.example.com [--at ADDRESS]
//
// It looks at every page on a PC, a tablet and two phones, in both looks, and compares the
// numbers on it with what the API answers. Then it uses them: with the keys,
// the pointer, bad values, and without a server. docs/UI.md has the rules.
//
// With --live it only looks at the pages of a site that is running, and lets
// nothing out of the browser that could change something there.

import { mkdirSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { browser, demo, wait } from "./browser.mjs";

const PAGES = { today: "/", goals: "/goals", achievements: "/achievements", history: "/history", shelf: "/shelf", charts: "/charts", anki: "/charts?show=anki", words: "/charts?show=words", kanji: "/charts?show=kanji", settings: "/settings" };
const SIZES = [[1440, 900], [768, 1024], [390, 844], [360, 780]];
/** Where the arrangement is another one again: a small laptop and a large screen. */
const WIDE = [[1024, 768], [2560, 1440]];
const option = (name) => {
  const at = process.argv.indexOf(name);
  if (at > 0 && !process.argv[at + 1]) throw Error(`${name} needs a value`);
  return at > 0 && process.argv[at + 1];
};
const shots = option("--shots");
const live = option("--live");
if (shots) mkdirSync(shots, { recursive: true });

let problems = 0;
let checks = 0;
function check(good, what, more = "") {
  checks++;
  if (good) return;
  problems++;
  console.log(`FAIL  ${what}${more === "" ? "" : `: ${typeof more === "string" ? more : JSON.stringify(more)}`}`);
}

const site = live ? { url: live.replace(/\/$/, "") } : await demo();
const b = await browser({ at: option("--at") });
if (live) {
  await b.readOnly();
  // Years of real history have other widths and labels than a week.
  PAGES["charts-year"] = "/charts?range=year";
  PAGES["charts-all"] = "/charts?range=all";
  PAGES["anki-all"] = "/charts?show=anki&range=all";
  PAGES["words-all"] = "/charts?show=words&range=all";
  PAGES["kanji-all"] = "/charts?show=kanji&range=all&by=jlpt";
}
const text = (place = "#main") => b.js(`document.querySelector(${JSON.stringify(place)}).innerText.replaceAll("\\u00a0", " ")`);
const ask = (path) => b.js(`fetch("/api/v1${path}").then((answer) => answer.json())`);
const click = (selector) => b.js(`document.querySelector(${JSON.stringify(selector)}).click()`);
const type = (selector, value) => b.js(`(() => {
  const field = document.querySelector(${JSON.stringify(selector)});
  field.value = ${JSON.stringify(value)};
  for (const name of ["input", "change"]) field.dispatchEvent(new Event(name, { bubbles: true }));
})()`);
const says = (part, place = "#main") => b.until(`document.querySelector(${JSON.stringify(place)})?.innerText.replaceAll("\\u00a0", " ").includes(${JSON.stringify(part)})`, `“${part}” in ${place}`);
const closed = () => b.until("!document.querySelector('dialog')", "the dialog to close")
  .catch(async (error) => { throw Error(`${error.message}. It says “${await text("dialog")}”`); });

// The page of the title with the most in it. A real log may have none.
await b.view(1440, 900);
await b.open(site.url);
const { titles: known } = await ask("/titles");
const theirNames = [...new Set(known.flatMap(({ title, names }) => [title, ...(names ?? []).map((one) => one.title)]))].filter((name) => /[^\p{L}\p{N}\s]|missed|failed|behind|lost/iu.test(name)).toSorted((a, b) => b.length - a.length);
const most = known.toSorted((a, b) => b.seconds - a.seconds)[0];
if (most) PAGES.title = `/shelf?title=${most.id}`;
// And one that nothing is known about, with a cover made from its title.
const bare = known.find((title) => !title.cover && title.id !== most.id);
if (bare) PAGES["title-bare"] = `/shelf?title=${bare.id}`;

/* ---------- What every page has to keep ---------- */

/** Each piece of visible text with its colour, size and place. */
const PIECES = `(() => {
  const found = [], walker = document.createTreeWalker([...document.querySelectorAll("dialog[open]")].at(-1) ?? document.body, NodeFilter.SHOW_TEXT);
  while (walker.nextNode()) {
    const node = walker.currentNode, element = node.parentElement;
    // What is folded away has a place too, but can't be seen.
    if (!node.data.trim() || !element.checkVisibility() || element.closest("script, noscript, .vh, .skip, option, :disabled")) continue;
    const range = document.createRange();
    range.selectNodeContents(node);
    const style = getComputedStyle(element), size = parseFloat(style.fontSize);
    // The third line of a name that is cut off after two has a place as well,
    // and so has a row of a long list that is scrolled out of it.
    const cut = style.webkitLineClamp === "none" ? Infinity : element.getBoundingClientRect().bottom;
    const list = element.closest(".places")?.getBoundingClientRect();
    for (const { left, top, width, height } of range.getClientRects()) {
      if (list && (top < list.top || top + height > list.bottom)) continue;
      if (top + height / 2 < cut && width > 3 && height > 3 && left >= 0 && left + width <= innerWidth && top >= 0 && top + height <= innerHeight)
        found.push({ text: node.data.trim().slice(0, 40), colour: style.color, size, bold: +style.fontWeight >= 700, left, top, width, height });
    }
  }
  return found;
})()`;

/** The contrast of each piece with the pixels behind it, the worst 5% left out. */
const CONTRAST = `(async (picture, pieces) => {
  // Not from a data address: Michi's own policy refuses those.
  const image = await createImageBitmap(new Blob([Uint8Array.from(atob(picture), (letter) => letter.charCodeAt(0))]));
  const canvas = Object.assign(document.createElement("canvas"), { width: image.width, height: image.height });
  const context = canvas.getContext("2d", { willReadFrequently: true });
  context.drawImage(image, 0, 0);
  const linear = (v) => ((v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
  const light = (r, g, b) => 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
  // A colour can be written in many ways, such as oklch(). As a pixel it is always red, green and blue.
  const pixel = Object.assign(document.createElement("canvas"), { width: 1, height: 1 }).getContext("2d", { willReadFrequently: true });
  const inkOf = (colour) => {
    pixel.clearRect(0, 0, 1, 1);
    pixel.fillStyle = colour;
    pixel.fillRect(0, 0, 1, 1);
    return light(...pixel.getImageData(0, 0, 1, 1).data);
  };
  return pieces.map((piece) => {
    const { data } = context.getImageData(Math.round(piece.left), Math.round(piece.top), Math.max(1, Math.round(piece.width)), Math.max(1, Math.round(piece.height)));
    const ink = inkOf(piece.colour), ratios = [];
    for (let i = 0; i < data.length; i += 12) {
      const paper = light(data[i], data[i + 1], data[i + 2]);
      ratios.push((Math.max(ink, paper) + 0.05) / (Math.min(ink, paper) + 0.05));
    }
    ratios.sort((a, b) => a - b);
    return { ...piece, ratio: ratios[Math.floor(ratios.length * 0.05)] };
  });
})`;

let measured = 0;
let lowest = 99;
let palest = "";
async function readable(where) {
  const pieces = await b.js(PIECES);
  await b.js(`(() => {
    const sheet = new CSSStyleSheet();
    sheet.replaceSync("* { color: transparent !important; caret-color: transparent !important }");
    document.adoptedStyleSheets = [sheet];
  })()`);
  await wait(60);
  const picture = await b.picture();
  await b.js("document.adoptedStyleSheets = []");
  const results = await b.js(`${CONTRAST}(${JSON.stringify(picture)}, ${JSON.stringify(pieces)})`);
  measured += results.length;
  for (const { text, ratio, size, bold } of results) {
    if (ratio < lowest) [lowest, palest] = [ratio, `“${text}”, ${where}`];
    check(ratio >= (size >= 24 || (bold && size >= 18.66) ? 3 : 4.5), `${where}: contrast of “${text}”`, `${ratio.toFixed(2)}:1`);
    check(size >= 12, `${where}: size of “${text}”`, `${size}px`);
  }
}

/** Text that is printed over other text, which neither contrast nor overflow shows. Compares the
 * lines of every visible piece, on the whole page and not only in the window. */
const OVERLAPS = `(() => {
  const lines = [], walker = document.createTreeWalker([...document.querySelectorAll("dialog[open]")].at(-1) ?? document.body, NodeFilter.SHOW_TEXT);
  // What a box cuts off can't be seen, as in a long table or a folded description.
  const cuts = (element) => {
    const found = [];
    for (let box = element; box && box !== document.body; box = box.parentElement) if (getComputedStyle(box).overflowY !== "visible") found.push(box.getBoundingClientRect());
    return found;
  };
  // These lie over the page on purpose, on a ground of their own.
  const floats = (element) => {
    for (let box = element; box && !box.matches("dialog, body"); box = box.parentElement) if (box.matches(".tip") || getComputedStyle(box).position === "fixed") return true;
    return false;
  };
  while (walker.nextNode()) {
    const node = walker.currentNode, element = node.parentElement;
    if (!node.data.trim() || element.closest("script, noscript, .vh, .skip, option, svg") || !element.checkVisibility({ opacityProperty: true, visibilityProperty: true }) || floats(element)) continue;
    const range = document.createRange(), style = getComputedStyle(element), boxes = cuts(element);
    range.selectNodeContents(node);
    // The letters take about 0.7 of the font's size, in the middle of their line.
    const half = parseFloat(style.fontSize) * 0.35, upright = style.writingMode.startsWith("vertical");
    for (const place of range.getClientRects()) {
      if (place.width < 4 || place.height < 4) continue;
      const x = (place.left + place.right) / 2, y = (place.top + place.bottom) / 2;
      const line = upright ? { left: x - half, right: x + half, top: place.top, bottom: place.bottom } : { left: place.left, right: place.right, top: y - half, bottom: y + half };
      for (const box of boxes) {
        for (const side of ["left", "top"]) line[side] = Math.max(line[side], box[side]);
        for (const side of ["right", "bottom"]) line[side] = Math.min(line[side], box[side]);
      }
      if (line.right - line.left > 3 && line.bottom - line.top > 2) lines.push({ node, ...line });
    }
  }
  lines.sort((a, b) => a.top - b.top);
  const found = new Set();
  lines.forEach((a, i) => {
    for (let j = i + 1; j < lines.length && lines[j].top < a.bottom - 2; j++) {
      const b = lines[j];
      if (a.node !== b.node && Math.min(a.right, b.right) - Math.max(a.left, b.left) > 3 && Math.min(a.bottom, b.bottom) - b.top > 2) found.add([a, b].map(({ node }) => "“" + node.data.trim().slice(0, 30) + "”").join(" and "));
    }
  });
  return [...found];
})()`;

/** Names, sizes, IDs, punctuation, and no text over other text. */
async function keepsTheRules(where) {
  // Rows far down the shelf are laid out only when they are near.
  await b.js("document.querySelectorAll('.shelf li').forEach((row) => { row.style.contentVisibility = 'visible'; })");
  const found = await b.js(`(() => {
    const all = (selector) => [...document.querySelectorAll(selector)].filter((element) => element.checkVisibility() && !element.closest(".vh"));
    const name = (element) => element.getAttribute("aria-label") || element.labels?.[0]?.textContent.trim() || element.textContent.trim();
    const controls = all("button, a, select, input, summary, [role=slider]");
    const ids = [...document.querySelectorAll("[id]")].map((element) => element.id);
    // What is behind an open dialog can't be reached, so “Add Time” there and in it are no two. Of two dialogs, as when a
    // card of Wrapped is saved, that goes for the lower one.
    const modal = [...document.querySelectorAll("dialog:modal")].at(-1);
    const names = all("button").filter((element) => !modal || modal.contains(element)).map(name);
    return {
      nameless: controls.filter((element) => !name(element)).map((element) => element.outerHTML.slice(0, 80)),
      small: controls.filter((element) => !element.matches("[type=radio], [role=switch]") && !element.disabled).map((element) => [name(element).slice(0, 30), ...["width", "height"].map((side) => Math.round(element.getBoundingClientRect()[side] * 10) / 10)]).filter(([, width, height]) => width < 44 || height < 44),
      twice: ids.filter((id, i) => ids.indexOf(id) !== i),
      // Something can be cut short with dots, but no label asks for more with them.
      dots: controls.filter((element) => !element.closest(".theirs") && element.matches("button, a, summary")).flatMap((element) => [element.innerText, element.getAttribute("aria-label") ?? "", element.title]).filter((label) => /(…|\\.\\.)\\s*$/.test(label)),
      sameName: names.filter((label, i) => names.indexOf(label) !== i),
      headings: document.querySelectorAll("h1").length,
      // What a site says about a title isn't written by these rules.
      text: [...document.querySelectorAll(".theirs")].reduce((text, theirs) => text.replace(theirs.innerText, ""), document.body.innerText) + "\\n" + [...document.querySelectorAll("[aria-label]")].map((element) => element.getAttribute("aria-label")).join("\\n"),
    };
  })()`);
  const sideways = await b.sideways();
  check(sideways <= 0, `${where}: scrolls sideways`, sideways);
  const over = await b.js(OVERLAPS);
  check(!over.length, `${where}: text over other text (${over.length})`, over.slice(0, 3));
  const fallen = await b.js("[...document.querySelectorAll('.huge.line [aria-hidden] > span, .figure [aria-hidden] > span')].filter((figure) => figure.querySelector('small') && figure.querySelector('small').getBoundingClientRect().left < figure.getBoundingClientRect().left + 5).length");
  check(!fallen, `${where}: the unit of the large number stands next to it`, fallen);
  const away = await b.js("[...document.querySelectorAll('.axis span, .ticks span, .lines span, .month-names span')].filter((label) => { const { left, right } = label.getBoundingClientRect(); return left < 0 || right > innerWidth; }).map((label) => label.innerText)");
  check(!away.length, `${where}: the labels of a chart stay on the screen`, away);
  for (const key of ["nameless", "small", "twice", "sameName", "dots"]) check(!found[key].length, `${where}: ${key} (${found[key].length})`, found[key].slice(0, 3));
  check(found.headings === 1, `${where}: one main heading`, found.headings);
  // Nor are the titles themselves, the longest first.
  for (const name of theirNames) found.text = found.text.replaceAll(name, "");
  for (const [pattern, what] of [[/\.\.\./, "three dots"], [/\w'\w/, "straight apostrophe"], [/"/, "straight quote"], [/ - /, "hyphen as a dash"], [/undefined|NaN|\[object|null/, "broken value"], [/\b(missed|failed|behind|lost)\b/i, "unkind word"]]) {
    const match = found.text.match(pattern);
    check(!match, `${where}: ${what}`, match ? found.text.slice(Math.max(0, match.index - 30), match.index + 30) : "");
  }
}

for (const dark of [false, true]) {
  for (const [width, height] of SIZES) {
    for (const [name, path] of Object.entries(PAGES)) {
      const where = `${name} ${width} ${dark ? "dark" : "light"}`;
      await b.view(width, height, { dark });
      await b.open(site.url + path);
      if (shots) {
        await b.view(width, height, { dark, scale: width < 700 ? 2 : 1 });
        await wait(150);
        await b.picture(`${shots}/${name}-${width}-${dark ? "dark" : "light"}.png`);
      }
      await keepsTheRules(where);
      if (width < 700) check((await b.js("innerHeight - document.querySelector('nav').getBoundingClientRect().bottom")) === 0, `${where}: the page bar is at the bottom`);
      // The whole page at once.
      const long = await b.js("document.documentElement.scrollHeight");
      await b.view(width, Math.max(long, height), { dark });
      await wait(200);
      if (shots) await b.picture(`${shots}/full-${name}-${width}-${dark ? "dark" : "light"}.png`);
      await readable(where);
    }
  }
}

for (const [width, height] of WIDE) {
  await b.view(width, height);
  for (const [name, path] of Object.entries(PAGES)) {
    await b.open(site.url + path);
    await keepsTheRules(`${name} ${width} light`);
  }
}

const tally = () => `${checks} checks, ${problems} problems. ${measured} pieces of text measured, the lowest contrast is ${lowest.toFixed(2)}:1 (${palest}).`;

if (live) {
  check(!b.stopped.length, "opening a page changes nothing", b.stopped);
  check(!b.logs.length, "no errors in the console", b.logs.slice(0, 5));
  console.log(tally());
  await b.close();
  process.exit(problems ? 1 : 0);
}

// New milestones stay until they close them, and then stay away.
const other = await demo();
await b.view(1440, 900);
await b.open(other.url);
check(await b.js("!!document.querySelector('.news')"), "new milestones are on Today");
await b.js("document.querySelector('#title-after').click()");
check(await b.js("!!document.querySelector('.news')"), "they stay when they turn to another title");
await b.js("document.querySelector('#news-close').click()");
await b.js("document.querySelector('#title-after').click()");
check(!(await b.js("document.querySelector('.news:has(#news-close)')")), "closed ones don't come back");

// The same with an achievement, which leads to all of them.
const [earnedNow] = await b.js("fetch('/api/v1/achievements').then((answer) => answer.json()).then(({ latest }) => latest)");
await says(earnedNow.name, ".news");
await b.until("fetch('/api/v1/today').then((answer) => answer.json()).then((today) => !today.achievements_new.length)", "a shown one to be old");
await b.js("document.querySelector('#earned-close').click()");
await b.js("document.querySelector('#title-after').click()");
check(!(await b.js("document.querySelector('.news')")), "one press closes the note about an achievement");
await b.open(`${other.url}/goals`);
await click("#all-achievements");
await b.until("document.querySelector('h1').innerText === 'Achievements'", "the page of achievements");
check((await b.js("document.querySelector('nav [aria-current]').innerText")) === "Goals", "Goals is marked while achievements are open");
const stamps = await b.js("fetch('/api/v1/achievements').then((answer) => answer.json())");
const eachStamp = stamps.groups.flatMap((group) => group.achievements);
check(eachStamp.filter((one) => one.day).length === stamps.earned, "the API counts what is earned", stamps.earned);
await says(`${stamps.earned} earned`);
check((await b.js("document.querySelectorAll('.stamp .badge.earned').length")) === stamps.earned, "each one that is earned has a full badge");
check((await b.js("document.querySelectorAll('.stamp').length")) === eachStamp.length, "and every other one is there too");
check((await b.js("[...document.querySelectorAll('.stamp .badge.open')].every((badge) => !badge.parentElement.querySelector('.ok')) && [...document.querySelectorAll('.stamp .badge.earned')].every((badge) => badge.parentElement.querySelector('.ok'))")), "a tick says the same as the colour");
await b.js("document.querySelectorAll('#main details').forEach((details) => (details.open = true))");
for (const one of eachStamp.filter((one) => one.text)) await says(one.text);
for (const [width, height] of [[1440, 900], [360, 780]]) {
  await b.view(width, height);
  await keepsTheRules(`achievements, all unfolded, ${width}`);
}
await b.view(1440, 900);
await b.open(`${other.url}/settings`);
await click("#show-earned");
await b.until("fetch('/api/v1/settings').then((answer) => answer.json()).then((settings) => !settings.achievements)", "achievements to be hidden");
await b.open(`${other.url}/goals`);
check(!(await b.js("document.querySelector('#achievements')")), "Goals has none while they are hidden");
await b.open(`${other.url}/achievements`);
await says("Achievements Are Hidden");
await keepsTheRules("hidden achievements");
await click("#show-achievements");
await says(`${stamps.earned} earned`);
other.stop();

/* ---------- The numbers are those of the API ---------- */

const num = (n) => new Intl.NumberFormat("en-GB").format(n);
const length = (seconds) => {
  const [hours, minutes] = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60];
  return hours && minutes ? `${num(hours)} h ${minutes} min` : hours ? `${num(hours)} h` : `${minutes} min`;
};
/** Checks that a page has all of these, and shows them side by side. */
async function has(page, numbers) {
  const shown = (await text()).replace(/\s+/g, " ");
  console.log(`\n${page}: the API says → the page says`);
  for (const [what, sent, expected] of numbers) {
    const place = shown.indexOf(expected);
    check(place >= 0, `${page}: ${what}`, `“${expected}” isn’t on the page`);
    console.log(`  ${what} = ${JSON.stringify(sent)} → ${place >= 0 ? `“${expected}”` : "not there"}`);
  }
}

await b.view(1440, 900);
await b.open(site.url);
const today = await ask("/today");
const set = (await ask("/goals")).goals;
const targetOf = (kind) => set.find((goal) => goal.kind === kind).target;
await has("Today", [
  ["seconds", today.seconds, `${length(today.seconds)} of Japanese today`],
  ["goal.reached_at", today.goal.reached_at, `Goal of 2 h reached at ${today.goal.reached_at.slice(11, 16)}`],
  ["streak.days", today.streak.days, `${today.streak.days} days in a row`],
  ["streak.longest", today.streak.longest, `${today.streak.longest} days is the longest streak`],
  ["streak.at_goal_last_30", today.streak.at_goal_last_30, `${today.streak.at_goal_last_30} of the last 30 days at goal`],
  ["week.percent", today.week.percent, `${length(today.week.seconds)} this week`],
  ["week.target", today.week.percent, `${today.week.percent}% of 16 h.`],
  ["week.text", today.week.text, today.week.text],
  ["week.pace.text", today.week.pace.text, today.week.pace.text],
  ["cards", today.cards, `${num(today.cards)} of ${num(targetOf("daily_cards"))} today, `],
  ["characters", today.characters, `${num(today.characters)} of ${num(targetOf("daily_characters"))} today, `],
  ["cards_mined", today.cards_mined, `${num(today.cards_mined)} mined today`],
  ...today.activities.map((activity) => [activity.name, activity.seconds, `${activity.name} ${length(activity.seconds)}`]),
  ...today.entries.map((entry) => [`entry from ${entry.source}`, entry.counted, `${entry.start.slice(11, 16)} – ${entry.end.slice(11, 16)}`]),
]);

// The title they are on: first the latest, then the one before.
const numbersOf = (title) => {
  const { session, facts, left } = title;
  const more = title.sessions > 1;
  const which = session.day === today.day ? "this session" : "last session";
  return [
    ["title", title.title, title.title],
    ["facts.type", facts.type, facts.type],
    ["facts.genres", facts.genres, facts.genres.join(", ")],
    ["seconds", title.seconds, `Time ${length(title.seconds)}`],
    ["characters", title.characters, `Characters ${num(title.characters)}`],
    ...(more ? [["session.seconds", session.seconds, `${length(session.seconds)} ${which}`], ["session.characters", session.characters, `${num(session.characters)} ${which}`]] : []),
    ["session.start", session.start, `${session.start.slice(11, 16)} – ${session.end.slice(11, 16)}`],
    ["session.day", session.day, more ? "Last session" : "Session"],
    ...(more ? [["speed", title.speed, `Characters an hour ${num(title.speed)}`], ["days", title.days, `Sessions ${num(title.sessions)} on ${num(title.days)} days`]] : []),
    ...(left ? [["left.percent", left.percent, `${left.percent}% of ${num(title.length)} characters`], ["left.seconds", left.seconds, `about ${Math.round(left.seconds / 3600)} h to go`]] : []),
  ];
};
/** Like has(), for one part of the page. */
async function partHas(place, numbers) {
  const shown = (await text(place)).replace(/\s+/g, " ");
  for (const [what, sent, expected] of numbers) check(shown.includes(expected), `${place} on Today: ${what} = ${JSON.stringify(sent)}`, `“${expected}” isn’t in “${shown}”`);
}
const [latest, before] = today.titles;
check(today.titles.length === 2 && latest.title === "竜と編む冬のマフラー" && before.title === "潮待ち島の郵便屋", "Today opens with the latest title", today.titles.map((title) => title.title));
await partHas("#now", numbersOf(latest));
const picture = (place) => b.until(`(() => { const picture = document.querySelector(${JSON.stringify(place)}); return picture?.complete && picture.naturalWidth > 0; })()`, `the picture ${place}`);
// Today has Michi's own colours, whatever the cover. The API sends them on a day without a title,
// and the first lines of app.css have the same ones, which a test in colours.rs checks.
const cardsAlone = await demo("--cards");
await b.open(cardsAlone.url);
const plain = await ask("/today");
check(!plain.titles.length, "a log with only Anki has no title");
cardsAlone.stop();
await b.open(site.url);
/** What the page wears, as the browser has worked it out. */
const worn = (names = ["ground", "ink", "spark"]) => b.js(`(() => { const style = getComputedStyle(document.documentElement); return ${JSON.stringify(names)}.map((name) => style.getPropertyValue("--" + name)); })()`);
const rgb = (colour) => `rgb(${[1, 3, 5].map((at) => parseInt(colour.slice(at, at + 2), 16)).join(", ")})`;
const wears = async ({ colours }, look, what) => {
  const [page, sent] = [await worn(), ["ground", "ink", "spark"].map((name) => rgb(colours[look][name]))];
  check(page.join() === sent.join(), `${what}: the page wears the colours of the API`, [page, sent]);
};
await picture("#now img");
await wears(plain, "light", latest.title);
await b.js("document.querySelector('#title-after').focus()");
await b.press("Enter");
await partHas("#now", numbersOf(before));
await picture("#now img");
await wears(plain, "light", before.title);
check((await b.js("document.activeElement.id")) === "title-after", "the focus stays on the button for the next title");
check((await b.js("document.querySelector('#now img').alt")) === "Cover of 潮待ち島の郵便屋", "the large cover says what it is");
check((await text("#heard")) === "潮待ち島の郵便屋, title 2 of 2", "turning to a title is said", await text("#heard"));
check(await b.js("[...document.querySelectorAll('#main img')].every((image) => image.hasAttribute('alt') && image.getAttribute('width') && image.getAttribute('height') && image.loading === 'lazy')"), "every picture has a text, a size, and loads when it is needed");
check((await b.js("document.querySelectorAll('.log .thumb img').length")) === 2, "a cover next to both entries with a title");
await click("#description-more");
check((await b.js("document.querySelector('#description-more').getAttribute('aria-expanded')")) === "true", "Read More opens the description");
await b.js("window.kept = document.querySelector('#now img')");
await b.js("document.dispatchEvent(new Event('visibilitychange'))");
await b.view(1440, 900, { dark: true });
await b.until("document.documentElement.dataset.theme === 'dark'", "the dark look");
await wait(50);
await wears(plain, "dark", "the dark look");
check(await b.js("window.kept === document.querySelector('#now img')"), "a cover that stays isn't loaded again");
await b.view(1440, 900);
await click("#now-title");
await b.until("document.querySelector('h1').innerText === '潮待ち島の郵便屋'", "the page of the title on Today");
check((await b.js("document.querySelector('#wall img').alt")) === "Cover of 潮待ち島の郵便屋", "the page of a title has its cover next to it");
await wears(before, "light", "the page of a title");
await click("#all-titles");
await b.until("document.querySelector('h1').innerText === 'Shelf'", "the shelf");
check(!(await b.js("document.querySelector('#wall').children.length")), "the other pages have no cover next to them");
check(JSON.stringify((await ask("/activities")).colours) === JSON.stringify(plain.colours), "the API has Michi's own colours for every page about all titles");
await wears(plain, "light", "a page about all titles");
for (const path of ["/goals", "/achievements", "/history", "/charts", "/settings"]) {
  await b.open(site.url + path);
  await wears(plain, "light", path);
  check((await b.js("document.documentElement.scrollHeight")) !== 901, `${path}: not a pixel higher than the window`);
}
await b.open(`${site.url}/shelf`);

// The cover is whole and of a normal size, and the page has its whole width for their study.
for (const [width, height] of [[1440, 700], [1440, 900], [2560, 1440], [1024, 768], [768, 1024]]) {
  await b.view(width, height);
  await b.open(site.url);
  await picture("#now img");
  await keepsTheRules(`Today ${width} × ${height}`);
  const shape = await b.js("(() => { const picture = document.querySelector('#now img'), { width, height } = picture.getBoundingClientRect(); return (width / height) / (picture.naturalWidth / picture.naturalHeight); })()");
  check(Math.abs(shape - 1) < 0.01, `Today ${width} × ${height}: the cover is whole`, shape);
  const share = await b.js("(() => { const { width, height } = document.querySelector('#now img').getBoundingClientRect(); return (width * height) / (innerWidth * innerHeight); })()");
  check(share < 0.1 && !(await b.js("document.querySelector('#wall').children.length")), `Today ${width} × ${height}: the cover takes less than a tenth of the window`, share);
  if (width === 1440 && height === 900) check((await b.js("document.querySelector('#day .figure').getBoundingClientRect().bottom")) < height, "the title and the day are in the first window");
  await b.view(width, await b.js("document.documentElement.scrollHeight"));
  await wait(150);
  await readable(`Today ${width} × ${height}`);
}

// What didn't change stays on the page, and with it the focus, a selection, and where a screen
// reader is reading.
await b.view(1440, 900);
await b.open(site.url);
await b.js("window.kept = [...document.querySelectorAll('#main > *')]");
await click("#title-after");
const stayed = await b.js("[...document.querySelectorAll('#main > *')].map((part, i) => part === window.kept[i])");
check(stayed.filter((same) => !same).length <= 1, "only the title changes when they turn to another", stayed);

// Deleting with the keys: Undo has the focus, and then the entry that is back.
const [lastEntry] = today.entries.toReversed();
await b.js(`document.querySelector("#edit-${lastEntry.id}").focus()`);
await b.press("Tab");
check((await b.js("document.activeElement.id")) === `delete-${lastEntry.id}`, "Tab goes from Edit to Delete");
await b.press("Enter");
await says("Deleted", "#note");
check((await b.js("document.activeElement.id")) === "note-action", "after Delete the focus is on Undo", await b.js("document.activeElement.id"));
await b.press("Enter");
await b.until(`document.activeElement?.id === "edit-${lastEntry.id}"`, "the focus on the entry that is back");

// A cover that doesn't load gives way to the poster, and stays away.
await b.cdp("Network.setCacheDisabled", { cacheDisabled: true });
await b.cdp("Network.setBlockedURLs", { urls: [`*${latest.cover.large}`] });
await b.open(site.url);
await b.until("!!document.querySelector('#now .cover.made')", "the name in place of a cover that doesn't load");
check((await text("#now .cover.made")).replace(/\s/g, "") === "竜と編む冬のマフラー", "a cover that is made has the title");
await keepsTheRules("Today without a cover that loads");
await b.cdp("Network.setBlockedURLs", { urls: [] });
await b.cdp("Network.setCacheDisabled", { cacheDisabled: false });
b.logs.splice(0, b.logs.length, ...b.logs.filter((log) => !log.includes("ERR_BLOCKED_BY_CLIENT")));

// Behind one press on a phone, and nothing is lost.
await b.view(390, 844);
await b.open(site.url);
check(!(await b.js("document.querySelector('#more-now').open")), "on a phone the description of the title is folded");
check(await b.js("document.querySelector('#to-settings').checkVisibility() && !document.querySelector('.nav[href=\"/settings\"]').checkVisibility() && [...document.querySelectorAll('.nav')].filter((link) => link.checkVisibility()).length === 5"), "a phone has five pages in the bar, and Settings above");
await partHas("#now", numbersOf(latest));
await click("#more-now summary");
await says(latest.facts.description.slice(0, 20), "#now");
await keepsTheRules("the description unfolded on a phone");
const order = await b.js("['#now', '#day .figure', '.log', '#week', '#counts', '#year'].map((place) => document.querySelector(place).getBoundingClientRect().top)");
check(order.every((top, i) => !i || top > order[i - 1]), "a phone has the title, the day with its entries, and then the week", order);

// Nothing may move when the covers and the fonts arrive.
await b.cdp("Page.addScriptToEvaluateOnNewDocument", { source: "window.moved = 0; new PerformanceObserver((list) => { for (const shift of list.getEntries()) if (shift.sources.some(({ node }) => node?.nodeType === 1 && node.closest('#main'))) window.moved += shift.value; }).observe({ type: 'layout-shift', buffered: true });" });
for (const [width, height] of SIZES) {
  await b.view(width, height);
  await b.open(site.url);
  await picture("#now img");
  await b.js("document.fonts.ready.then(() => true)");
  await wait(200);
  check(await b.js("document.fonts.check('800 20px Seed') && document.fonts.check('400 20px Seed')"), `Today ${width}: the font is there`);
  check((await b.js("window.moved")) < 0.01, `Today ${width}: nothing jumps`, await b.js("window.moved"));
}

// The goal is reached: a small moment, once, and none with reduced motion.
const moves = () => b.js("document.getAnimations().map((animation) => animation.animationName ?? animation.transitionProperty)");
const forget = () => b.js("localStorage.removeItem('michi-last')");
await b.view(1440, 900, { still: false });
await forget();
await b.open(site.url);
check((await moves()).includes("fill"), "the day fills up when its goal is reached", await moves());
await b.open(site.url);
check(!(await moves()).includes("fill"), "only once", await moves());
await b.view(1440, 900);
await forget();
await b.open(site.url);
check(!(await moves()).length, "nothing moves with reduced motion", await moves());

// The week: every line is as long as its time on one scale, which the page names, and next to it
// is the same day of last week.
await b.open(site.url);
const recent = (await ask("/stats/series?by=day&from=2026-12-07&to=2026-12-20")).rows;
const bars = await b.js(`[...document.querySelectorAll("#week tbody tr")].map((row) => {
  const width = (selector) => row.querySelector(selector).getBoundingClientRect().width;
  const { left } = row.querySelector(".lines > div").getBoundingClientRect();
  return { words: row.innerText.replace(/\\s+/g, " "), now: width(".this"), then: width(".last"), from: row.querySelector(".this").getBoundingClientRect().left - left, rules: [...row.querySelectorAll(".rule")].map((rule) => rule.getBoundingClientRect().left - left) };
})`);
const names = await b.js("[...document.querySelectorAll('#week thead .lines span')].map((label) => label.innerText.replaceAll('\\u00a0', ' '))");
const marks = names.map((name) => name.split(" ").reduce((sum, part, i, all) => (part === "h" ? sum + all[i - 1] * 3600 : part === "min" ? sum + all[i - 1] * 60 : sum), 0));
check(bars.length === 7 && names.length >= 1, "The week: seven days and a scale", names);
const labels = await b.js("(() => { const { left } = document.querySelector('#week thead .lines > div').getBoundingClientRect(); return [...document.querySelectorAll('#week thead .lines span')].map((label) => { const place = label.getBoundingClientRect(); return (place.left + place.right) / 2 - left; }); })()");
check(labels.length === bars[0].rules.length && labels.every((place, i) => Math.abs(place - bars[0].rules[i]) < 1.5), "The week: each number of the scale stands on its line", [labels, bars[0].rules]);
const perSecond = bars[0].rules[0] / marks[0];
bars.forEach((row, i) => {
  const [then, now] = [recent[i], recent[i + 7]?.from <= "2026-12-18" ? recent[i + 7] : null];
  for (const [what, drawn, day] of [["this week", row.now, now], ["last week", row.then, then]]) {
    const seconds = day?.seconds ?? 0;
    check(Math.abs(drawn - (seconds ? Math.max(3, seconds * perSecond) : 0)) < 1.5, `The week: day ${i + 1} of ${what} is to scale`, [drawn, seconds * perSecond]);
    if (seconds) check(row.words.includes(length(seconds)), `The week: day ${i + 1} of ${what} says its time`, row.words);
  }
  check(Math.abs(row.from) < 1 && row.rules.join() === bars[0].rules.join(), `The week: day ${i + 1} begins at 0 and has the same scale`, row);
});
check((await b.js("['this', 'last'].map((kind) => { const [key, bar] = ['thead .key', 'tbody .lines'].map((place) => getComputedStyle(document.querySelector('#week ' + place + '.' + kind) ?? document.querySelector('#week ' + place + ' .' + kind)).backgroundColor); return key === bar && document.querySelector('#week thead .key.' + kind).parentElement.innerText.trim(); }).join()")) === "This week,Last week", "The week: the key names both lines, in their colours");

// An activity has one colour, in the bar of the day, below it and on its entries.
const tones = await b.js(`(() => {
  const colour = (element) => getComputedStyle(element).backgroundColor;
  const below = [...document.querySelectorAll("#day .kinds .sign")].map(colour);
  return { bar: [...document.querySelectorAll("#day .parts i")].map(colour), below, entries: [...document.querySelectorAll("#day .log .thumb")].map((thumb) => colour(thumb.querySelector("i") ?? thumb)) };
})()`);
check(tones.bar.join() === tones.below.join() && new Set(tones.bar).size === today.activities.length, "each activity has a colour of its own in the bar and in its key", tones);
check(today.entries.toReversed().every((entry, i) => tones.entries[i] === tones.bar[today.activities.findIndex(({ id }) => id === entry.activity_id)]), "an entry has the colour of its activity", tones);

// The last months: a square for each day, the same numbers, the keys, the buttons and the pointer.
const [first] = await b.js("import('/assets/year.js').then(({ yearDays }) => yearDays('2026-12-18'))");
const rows = (await ask(`/stats/series?by=day&from=${first}&to=2026-12-18`)).rows;
/** Which shade a day has to have: none, and then by the same steps as on Charts. */
const begin = (await ask("/stats/habits?year=2026")).year.steps.seconds;
const briefly = (seconds) => (seconds < 3600 ? `${seconds / 60} min` : seconds % 3600 ? `${Math.floor(seconds / 3600)} h ${(seconds % 3600) / 60} min` : `${seconds / 3600} h`);
check((await ask("/today")).steps.join() === begin.join() && begin[1] === begin[0] * 2 && begin[2] === begin[0] * 4, "The year: the shades begin where they do on Charts", begin);
const shadeOf = (seconds) => (seconds ? 1 + begin.filter((step) => seconds >= step).length : 0);
const squares = await b.js("[...document.querySelectorAll('#days rect:not(.here)')].map((square) => square.getAttribute('class'))");
check(first === "2026-01-01" && squares.join() === rows.map((row) => `s${shadeOf(row.seconds)}`).join(), "The year: a square for each day, in the shade of its time", [first, squares.length, rows.length]);
check((await b.js("document.querySelectorAll('#days .reached').length")) === rows.filter((row) => row.target && row.days_at_goal).length, "The year: a dot is a day at goal");
check((await text(".shades")).replace(/\s+/g, " ") === `none under ${briefly(begin[0])} from ${briefly(begin[0])} from ${briefly(begin[1])} ${briefly(begin[2])} or more goal reached`, "The year: the key names every shade", await text(".shades"));
// Each step differs clearly from the next, and all of them from the panel and a day without time.
for (const dark of [false, true]) {
  await b.view(1440, 900, { dark });
  await b.open(site.url);
  const shades = (await b.js("(() => { const style = getComputedStyle(document.querySelector('.shades i.s1').closest('section')); return [style, ...[1, 2, 3, 4].map((n) => getComputedStyle(document.querySelector('.shades i.s' + n)))].map((style) => style.backgroundColor); })()"))
    .map((colour) => colour.match(/[\d.]+/g).slice(0, 3).map(Number).map((v) => ((v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4))).map(([r, g, b]) => 0.2126 * r + 0.7152 * g + 0.0722 * b);
  const steps = shades.slice(1).map((shade, i) => (Math.max(shade, shades[i]) + 0.05) / (Math.min(shade, shades[i]) + 0.05));
  check(steps.every((step) => step >= 1.55), `The year ${dark ? "dark" : "light"}: each shade differs from the next`, steps);
  check(Math.max(...steps.slice(1)) / Math.min(...steps.slice(1)) < 1.25, `The year ${dark ? "dark" : "light"}: the steps are even`, steps);
}
await b.view(1440, 900);
await b.open(site.url);
const readsDay = async () => (await b.js("document.querySelector('#days').getAttribute('aria-valuetext')")).replaceAll("\u00a0", " ");
await b.js("document.querySelector('#days').focus()");
await b.press("ArrowUp");
check((await readsDay()).startsWith(`Friday 11 December: ${length(rows.at(-8).seconds)}`), "The year: the arrow keys read a day", await readsDay());
await says("Friday 11 December", ".picked");
await click("#day-before");
check((await readsDay()).startsWith("Thursday 10 December"), "The year: the buttons go by a day", await readsDay());
await click("#day-after");
// Wednesday the 9th is in the last week but one, in the third row.
const target = `[...document.querySelectorAll("#days rect:not(.here)")].at(-10)`;
await b.js(`scrollTo(0, ${target}.getBoundingClientRect().top + scrollY - 300)`);
const { left: x, top: y, width: w } = await b.js(`(({ left, top, width }) => ({ left, top, width }))(${target}.getBoundingClientRect())`);
await b.mouse("mouseMoved", x + w / 2, y + w / 2);
await says("Wednesday 9 December", ".picked");
await b.mouse("mouseMoved", 5, 5);
await says("Friday 11 December", ".picked");
await b.js("document.querySelector('#days').focus()");
await b.press("Enter");
await b.until("location.pathname === '/history' && location.search === '?day=2026-12-11'", "Enter to open the day");
await b.open(site.url);
await click("#earlier");
await b.until("location.search.includes('until=2025-12-31') && document.querySelector('#later')?.disabled === false", "the months before");
check((await b.js("document.querySelectorAll('#week tbody .ic').length")) === today.week.days_at_goal, "This Week stays this week when the months go back");
check((await text("#heard")) === "Jan 2025 – Dec 2025", "and they are said", await text("#heard"));
check(await b.js("document.querySelector('#earlier').disabled"), "nothing is before the first day");
check((await text("#year h2")) === "Jan 2025 – Dec 2025", "the months before say which they are", await text("#year h2"));
await keepsTheRules("the months before");
await b.js("document.querySelector('#later').focus()");
await b.press("Enter");
await b.until("!location.search.includes('until=') && document.querySelector('#later').disabled", "today again");
check((await b.js("document.activeElement.id")) === "earlier", "the focus goes to the other arrow when one has nowhere to go", await b.js("document.activeElement.id"));

await b.open(`${site.url}/goals`);
const goals = await ask("/goals");
const milestones = await ask("/milestones");
await has("Goals", [
  ...goals.goals.map((goal) => [goal.kind, goal.done, goal.kind.endsWith("minutes") ? `${length(goal.done * 60)} of ${length(goal.target * 60)}` : `${num(goal.done)}${goal.kind === "weekly_days" ? " days" : ""} of ${num(goal.target)}`]),
  ["streak.text", goals.streak.days, goals.streak.text],
  ["streak.goal_days_last_30", goals.streak.goal_days_last_30, `${goals.streak.goal_days_last_30.reached} of ${goals.streak.goal_days_last_30.set} days at goal`],
  ["best_week.seconds", goals.best_week.seconds, `Best week ${length(goals.best_week.seconds)}`],
  ["same_point_last_week", goals.week.same_point_last_week, `Last week at this point ${length(goals.week.same_point_last_week)}`],
  ...goals.plans.flatMap((plan) => [
    [`plan ${plan.kind}`, plan.done, plan.kind === "minutes" ? `${length(plan.done * 60)} of ${length(plan.target * 60)}` : `${num(plan.done)} of ${num(plan.target)} characters`],
    [`plan ${plan.kind}.text`, plan.a_day, plan.text],
    ...(plan.heading ? [[`plan ${plan.kind}.heading`, plan.heading.from, plan.heading.text]] : []),
  ]),
  ...goals.heading.map((next) => [`heading ${next.kind}`, next.target, `${next.name} ${next.a_day_text} ${next.when}`]),
  ["rest_days", goals.rest_days[0].days, "26 – 27 Dec Visiting family, 2 days"],
  ["milestones reached", milestones.reached.length, `${milestones.reached.length} reached`],
  ...milestones.next.map((next) => [`next ${next.key}`, next.left, `${next.left >= 1e6 ? `${(next.left / 1e6).toFixed(1)} million` : num(next.left)} to go`]),
]);

await b.open(`${site.url}/history?day=2026-12-09`);
const day = await ask("/days/2026-12-09");
const [week, month] = [await ask("/stats/summary?range=week&anchor=2026-12-09"), await ask("/stats/summary?range=month&anchor=2026-12-09")];
await has("History", [
  ["day.seconds", day.seconds, `Wednesday 9 December Day ${length(day.seconds)}`],
  ...day.activities.map((activity) => [activity.name, activity.seconds, `${activity.name} ${length(activity.seconds)}`]),
  ["day.cards", day.cards, `Cards reviewed ${num(day.cards)}`],
  ["day.characters", day.characters, `Characters read ${num(day.characters)}`],
  ...day.speed.map((kind) => [`speed of ${kind.activity}`, kind.speed, `Characters an hour ${num(kind.speed)} ${kind.activity}`]),
  ...day.entries.filter((entry) => entry.speed).map((entry) => [`speed of ${entry.title}`, entry.speed, `${num(entry.characters)} characters, ${num(entry.speed)} an hour`]),
  ["week.seconds", week.seconds, `Week 7 – 13 Dec ${length(week.seconds)}`],
  ["week.previous.seconds", week.previous.seconds, `The week before had ${length(week.previous.seconds)}.`],
  ["month.seconds", month.seconds, `Month December 2026 ${length(month.seconds)}`],
  ["month.goal_days", month.goal_days, `Days at goal ${month.goal_days.reached} of ${month.goal_days.set}`],
]);
const factRows = "[...document.querySelectorAll('.sums .facts')].map((facts) => [...facts.children].map((fact) => Math.round(fact.getBoundingClientRect().top)).join()).join(' ')";
check(new Set((await b.js(factRows)).split(" ")).size === 1, "History: the numbers of the week and the month stand level", await b.js(factRows));
const inMonth = await ask("/stats/series?by=day&from=2026-12-01&to=2026-12-18&titles=50");
check((await b.js("document.querySelectorAll('button.day').length")) === inMonth.rows.length, "History: a tile for each day");
check((await b.js("document.querySelectorAll('button.day .tick').length")) === inMonth.rows.filter((row) => row.target && row.days_at_goal).length, "History: a tick on each day at goal");
check(await b.js(`[...document.querySelectorAll('button.day')].map((day) => day.querySelector('img')?.getAttribute('src') ?? null).join()`) === inMonth.rows.map((row) => { const most = Math.max(...row.titles); return (most > 0 && inMonth.titles[row.titles.indexOf(most)].cover?.small) || null; }).join(), "History: a day has the cover of what it had most of");
await has("History, the month", inMonth.titles.map((title) => [title.title, title.seconds, `${title.title} ${length(title.seconds)}`]));
await click("#earlier-months");
await b.until("document.querySelector('#month-of-days h2').innerText === 'November 2026'", "the month before");
check((await b.js("document.querySelectorAll('button.day').length")) === 30, "a month that is over has all its days");
check((await text("#one-day h2")) === "Wednesday 9 December", "turning the month leaves the day", await text("#one-day h2"));
await keepsTheRules("the month before");
await click("#this-month");
await b.until("document.querySelector('#month-of-days h2').innerText === 'December 2026' && document.querySelector('#one-day h2').innerText.startsWith('Friday 18')", "this month and today");

// The old addresses still lead there.
await b.open(`${site.url}/history?view=titles&sort=time`);
check((await b.js("location.pathname + location.search")) === "/shelf?sort=time", "an old link to the list leads to the shelf");
await b.open(site.url + PAGES.title.replace("/shelf", "/history"));
check((await b.js("location.pathname + location.search")) === PAGES.title, "an old link to a title leads to its page");
await b.open(`${site.url}/shelf`);
const compact = (n) => (n >= 10000 ? new Intl.NumberFormat("en-GB", { notation: "compact", maximumFractionDigits: 1 }).format(n) : num(n));
await has("Shelf", [
  ["how many", known.length, `${known.length} titles, ${length(known.reduce((sum, title) => sum + title.seconds, 0))} in all`],
  ...known.map((title) => [title.title, title.seconds, `${length(title.seconds)}${title.characters ? `, ${compact(title.characters)} characters` : ""}`]),
  ...known.filter((title) => title.left).map((title) => ["left.percent", title.left.percent, `${title.left.percent}% read`]),
]);
const feet = await b.js("Object.values(Object.groupBy([...document.querySelectorAll('.stand .cover')].map((cover) => cover.getBoundingClientRect()), ({ bottom }) => Math.round(bottom / 40))).map((row) => Math.max(...row.map(({ bottom }) => bottom)) - Math.min(...row.map(({ bottom }) => bottom)))");
check(feet.every((apart) => apart < 1), "the covers in a row stand on one line", feet);
await b.open(site.url + PAGES.title);
await has("Title", [
  ["seconds", most.seconds, `Time ${length(most.seconds)}`],
  ["sessions and days", [most.sessions, most.days], `Sessions ${num(most.sessions)} on ${num(most.days)} days`],
  ["characters", most.characters, `Characters ${num(most.characters)}`],
  ["speed", most.speed, `Characters an hour ${num(most.speed)}`],
  ["cards_mined", most.cards_mined, `Cards mined ${num(most.cards_mined)}`],
  ["left.percent", most.left.percent, `${num(most.characters)} of ${num(most.length)} characters read.`],
  ["left.percent, large", most.left.percent, `${most.left.percent}% read`],
  ["left.text", most.left.text, most.left.text],
  ["length_source", most.length_source, `The length is from ${most.length_source.name}.`],
]);
const one = await ask(`/titles/${most.id}`);
check(one.rows.reduce((all, row) => all + row.seconds, 0) === most.seconds, "Title: the rows add up to its time");
check((await b.js("document.querySelectorAll('#speed .faint').length")) === one.rows.filter((row) => row.speed !== null).length, "Title: a dot for each speed");
check((await b.js("document.querySelectorAll('.entries .entry').length")) === 20, "Title: the first sessions");
check((await b.js("document.title")) === `${most.title} – Michi`, "Title: the window has its name");

for (const [range, from, to] of [["week", "2026-12-14", "2026-12-20"], ["month", "2026-12-01", "2026-12-31"], ["year", "2026-01-01", "2026-12-31"], ["all", "2025-06-02", "2026-12-18"]]) {
  await b.open(`${site.url}/charts?range=${range}`);
  const { rows } = await ask(`/stats/series?by=${range === "week" || range === "month" ? "day" : "week"}&from=${from}&to=${to}`);
  const sum = (key) => rows.reduce((all, row) => all + row[key], 0);
  await has(`Charts, ${range}`, [
    ["seconds", sum("seconds"), length(sum("seconds"))],
    ["characters", sum("characters"), `${num(sum("characters"))} characters`],
    ["cards", sum("cards"), `${num(sum("cards"))} cards`],
    ["known_cards", rows.findLast((row) => row.known_cards !== null).known_cards, `${num(rows.findLast((row) => row.known_cards !== null).known_cards)} now known`],
  ]);
  const [speed] = (await ask(`/stats/speed?by=${range === "week" || range === "month" ? "day" : "week"}&from=${from}&to=${to}`)).kinds;
  await has(`Speed, ${range}`, [
    ["speed", speed.speed, `${speed.activity}: ${num(speed.speed)} characters an hour, over ${length(speed.seconds)} of reading.`],
    ["faster", speed.faster.percent, speed.faster.text],
    ["faster.before", speed.faster.before.speed, `${num(speed.faster.now.speed)} in the last 4 weeks, ${num(speed.faster.before.speed)} in the 4 weeks up to`],
    ...speed.titles.map((title) => [title.title, title.speed, `Read for ${length(title.seconds)}, last on ${Number(title.last_day.slice(8))}`]),
  ]);
  check((await b.js("document.querySelectorAll('#speed .faint').length")) === speed.rows.filter((row) => row.speed !== null).length, `Speed, ${range}: a dot for each speed`);
  check((await b.js("document.querySelectorAll('#speed-hours').length")) === (speed.hours.length ? 1 : 0), `Speed, ${range}: hours only with enough reading`);
  const whole = await ask(`/stats/summary?range=${range}`);
  check(whole.seconds === sum("seconds"), `Charts, ${range}: the rows add up to the summary`, [whole.seconds, sum("seconds")]);
  // By title and by activity, the key to the colours has all of the time, and each colour its pattern.
  const inWords = (words) => { const [, hours, minutes] = words.match(/^(?:([\d,]+) h)? ?(?:(\d+) min)?$/) ?? []; return (Number((hours ?? "0").replace(",", "")) * 60 + Number(minutes ?? 0)) * 60; };
  for (const of of ["titles", "activities"]) {
    await b.js(`(() => { const choice = document.querySelector('[name=of][value=${of}]'); if (!choice.checked) choice.click(); })()`);
    await b.until(`document.querySelector('[name=of][value=${of}]')?.checked && [...document.querySelectorAll('#time > .shares b')].some((name) => name.innerText === '${of === "titles" ? "潮待ち島の郵便屋" : "Anki"}')`, `the ${of} in the key`);
    if (of === "activities") check(await b.js("location.search.includes('of=activities')"), `Charts, ${range}: the address says how the time is shown`);
    const parts = await b.js("[...document.querySelectorAll('#time > .shares li')].map((part) => ({ name: part.querySelector('b').innerText, time: part.querySelector('.len').innerText, weave: part.querySelector('.swatch rect:last-child').style.fill }))");
    const all = parts.reduce((all, part) => all + inWords(part.time.replaceAll("\u00a0", " ")), 0);
    // Each is cut to whole minutes.
    check(Math.abs(all - whole.seconds) <= parts.length * 60, `Charts, ${range}: the time by ${of} adds up`, [all, whole.seconds]);
    check(new Set(parts.map((part) => part.weave)).size === parts.length, `Charts, ${range}: each of the ${of} has a pattern of its own`, parts);
    if (range === "month") check((await b.js("document.querySelectorAll('#time-plot rect[style*=weave]').length")) > 10, `Charts, ${range}: the patterns are on the bars too, by ${of}`);
  }
}
// Anki has a view of its own, for the same periods.
const [soon, cardsNow] = [await ask("/anki/coming"), await ask("/anki/cards")];
for (const [range, by, from, to] of [["week", "day", "2026-12-14", "2026-12-20"], ["month", "day", "2026-12-01", "2026-12-31"], ["year", "week", "2026-01-01", "2026-12-31"], ["all", "week", "2025-06-02", "2026-12-18"]]) {
  await b.open(`${site.url}/charts?show=anki&range=${range}`);
  const looks = await ask(`/stats/anki?by=${by}&from=${from}&to=${to}`);
  const now = looks.rows.findLast((row) => row.mature !== null);
  const months = cardsNow.mined.slice(range === "all" ? 0 : -12);
  const sum = (rows, key) => rows.reduce((all, row) => all + row[key], 0);
  await has(`Anki, ${range}`, [
    ["known", now.known, `${num(now.known)} known cards`],
    ["retention", looks.retention, `${looks.retention} of 100 cards were remembered when they came back`],
    ["young, mature", [now.young, now.mature], `${num(now.learning + now.young + now.mature)} cards you have started`],
    ["suspended", now.suspended, num(now.suspended)],
    ["seconds", looks.seconds, length(looks.seconds)],
    ["seconds_a_card", looks.seconds_a_card, `${looks.seconds_a_card} s a card`],
    ["next_30_days", soon.next_30_days, `${num(soon.next_30_days)} cards come back, ${num(soon.next_7_days)} within a week`],
    ["ready", soon.ready, `${soon.ready} cards are ready now.`],
    ["mined_per_10000", looks.mined_per_10000, `${looks.mined_per_10000} cards for every 10,000 characters`],
    ["mined", sum(months, "cards"), `${num(sum(months, "known"))} of ${num(sum(months, "cards"))} are known by now`],
    ...cardsNow.titles.slice(0, 6).map((title) => [title.title, title.cards, `${num(title.known)} known ${num(title.cards)} cards`]),
  ]);
  check(sum(looks.rows, "due") === looks.due && sum(looks.rows, "remembered") === looks.remembered, `Anki, ${range}: the rows add up`);
  check((await b.js("document.querySelectorAll('#retention .faint').length")) === looks.rows.filter((row) => row.retention !== null).length, `Anki, ${range}: a dot for each number that is there`);
}
check(cardsNow.titles.some((title) => title.title === "潮待ち島の郵便屋" && title.title_id), "Anki: a tag leads to the title in the log");
await b.open(`${site.url}/charts?show=anki`);
await b.js("document.querySelector('[name=cards][value=all]').click()");
await says("cards in use", "#stages");
check((await b.js("location.search")).includes("show=anki") && (await b.js("location.search")).includes("cards=all"), "Anki: the address has the view and which cards");
// A table has the days with a number.
const december = (await ask("/stats/anki?by=day&from=2026-12-01&to=2026-12-18")).rows;
const withA = (key) => december.filter((row) => row[key] !== null).length;
for (const [chart, rows, head] of [
  ["retention", withA("retention"), "Day Of 100 Cards Trend Came Back Remembered"],
  ["stages", withA("mature"), "Day Mature Young Learning New Suspended"],
  ["review-time", 18, "Day Time Cards Answers Time per Card"],
  ["coming", 30, "Day Cards"],
  ["mining", withA("mined_per_10000"), "Day For 10,000 Characters Trend Cards Mined Characters"],
  ["mined", 12, "Month Mined Known Studied Not Studied Yet Suspended"],
]) {
  await b.js(`document.querySelector('#${chart}-plot').focus()`);
  check((await b.js(`document.querySelector('#${chart}-plot').getAttribute('aria-valuetext')`))?.length > 5, `Anki: the arrow keys read ${chart}`);
  await click(`#${chart}-flip`);
  check((await text(`#${chart} thead`)).replace(/\s+/g, " ").trim() === head, `Anki: the table of ${chart} has its columns`, await text(`#${chart} thead`));
  check((await b.js(`document.querySelectorAll('#${chart} tbody tr').length`)) === rows, `Anki: the table of ${chart} has all rows`, await b.js(`document.querySelectorAll('#${chart} tbody tr').length`));
}
await keepsTheRules("Anki, every table");
// The words have one too.
/** Chooses the file of a made-up GameSentenceMiner on the page. */
const sendWords = async () => {
  const { DatabaseSync } = await import("node:sqlite");
  const folder = mkdtempSync(`${tmpdir()}/michi-words-`);
  const file = new DatabaseSync(`${folder}/gsm.db`);
  file.exec(readFileSync(new URL("../tests/apps_data/gsm.sql", import.meta.url), "utf8"));
  file.close();
  const bytes = readFileSync(`${folder}/gsm.db`).toString("base64");
  rmSync(folder, { recursive: true });
  await b.js(`(() => {
    const files = new DataTransfer(), field = document.querySelector("#words-file");
    files.items.add(new File([Uint8Array.from(atob("${bytes}"), (letter) => letter.charCodeAt(0))], "gsm.db"));
    field.files = files.files;
    field.dispatchEvent(new Event("change", { bubbles: true }));
  })()`);
};
for (const [range, by, from, to] of [["week", "day", "2026-12-14", "2026-12-20"], ["month", "day", "2026-12-01", "2026-12-31"], ["year", "week", "2026-01-01", "2026-12-31"], ["all", "week", "2025-06-02", "2026-12-18"]]) {
  await b.open(`${site.url}/charts?show=words&range=${range}`);
  const words = await ask(`/stats/words?by=${by}&from=${from}&to=${to}`);
  const sum = (rows, key) => rows.reduce((all, row) => all + row[key], 0);
  await has(`Words, ${range}`, [
    ["new_words", words.new_words, `${num(words.new_words)} new words in ${num(words.characters)} characters, ${num(words.per_10000)} in every 10,000.`],
    ["known", words.met.of_100.known, `${words.met.of_100.known} of 100 words you meet are on a card you know`],
    ["different", words.met.known, `${num(words.met.known)} different words`],
    ["on no card", words.met.words - words.met.on_cards, `${num(words.met.words - words.met.on_cards)} different words. You may well know them anyway`],
    ...words.titles.slice(0, 6).map((title) => [title.title, title.new_words, num(title.new_words)]),
    ...words.to_learn.slice(0, 12).map((word) => [word.word, word.times, `${word.word} ${num(word.times)} times in ${word.titles.length} title`]),
  ]);
  check(sum(words.rows, "new_words") === words.new_words && sum(words.rows, "characters") === words.characters, `Words, ${range}: the rows add up`);
  check(sum(words.titles, "new_words") === words.new_words, `Words, ${range}: the titles add up`);
  check((await b.js("[...document.querySelectorAll('#word-cards .len')].reduce((all, part) => all + Number(part.innerText), 0)")) === 100, `Words, ${range}: the parts of 100 are 100`);
}
await b.open(`${site.url}/charts?show=words`);
check((await b.js("new Set([...document.querySelectorAll('#new-words .plot, #word-density .plot')].map((plot) => Math.round(plot.getBoundingClientRect().top))).size")) === 1, "the two charts of words start level");
const daysOfWords = (await ask("/stats/words?by=day&from=2026-12-01&to=2026-12-18")).rows;
for (const [chart, rows, head] of [["new-words", 18, "Day New Words Characters"], ["word-density", daysOfWords.filter((row) => row.per_10000 !== null).length, "Day In 10,000 Characters"]]) {
  await b.js(`document.querySelector('#${chart}-plot').focus()`);
  check((await b.js(`document.querySelector('#${chart}-plot').getAttribute('aria-valuetext')`))?.length > 5, `Words: the arrow keys read ${chart}`);
  await click(`#${chart}-flip`);
  check((await text(`#${chart} thead`)).replace(/\s+/g, " ").trim() === head, `Words: the table of ${chart} has its columns`, await text(`#${chart} thead`));
  check((await b.js(`document.querySelectorAll('#${chart} tbody tr').length`)) === rows, `Words: the table of ${chart} has all rows`, await b.js(`document.querySelectorAll('#${chart} tbody tr').length`));
}
await keepsTheRules("Words, both tables");
await click("#to-learn-more summary");
await keepsTheRules("Words, all that are worth a card");
// A word opens its lines, and a search finds others.
{
  const post = (path, body) => b.js(`fetch("/api/v1${path}", { method: "POST", headers: { "Content-Type": "application/json" }, body: ${JSON.stringify(JSON.stringify(body))} }).then((answer) => answer.json())`);
  const lines = () => b.js("[...document.querySelectorAll('.read-lines li > p:first-child')].map((line) => line.textContent)");
  const word = (await post("/lines/search", { search: "灯台" })).words[0];
  const all = await ask(`/words/${word.id}/lines?most=200`);
  const many = await post("/lines/search", { search: "の", most: 200 });
  check(word.lines > 20 && many.lines > 40, "the demo has enough lines for two pages", [word.lines, many.lines]);
  for (const [width, height] of SIZES) for (const dark of [false, true]) {
    const where = `${width} ${dark ? "dark" : "light"}`;
    await b.view(width, height, { dark });
    await b.open(`${site.url}/charts?show=words`);
    await b.js(`document.querySelector("#word-${word.id}").closest("details")?.setAttribute("open", "")`);
    await b.js(`document.querySelector("#word-${word.id}").focus()`);
    await b.press("Enter");
    await b.until("!!document.querySelector('dialog #word-lines')", "the lines of a word");
    check(JSON.stringify(await lines()) === JSON.stringify(all.found.slice(0, 20).map((line) => line.text)), `the lines of a word, ${where}: the newest 20`);
    check((await b.js("[...document.querySelectorAll('#word-lines mark')].map((mark) => mark.textContent).join()")) === Array(20).fill(word.word).join(), `the lines of a word, ${where}: the word is marked`);
    await keepsTheRules(`the lines of a word, ${where}`);
    if (shots) await b.picture(`${shots}/word-lines-${width}-${dark ? "dark" : "light"}.png`);
    // All of the dialog at once.
    await b.view(width, 3600, { dark });
    await wait(200);
    await readable(`the lines of a word, ${where}`);
    await b.view(width, height, { dark });
    await click("#word-lines-more");
    await b.until("document.querySelectorAll('#word-lines li').length > 20", "more lines");
    check(await b.js("document.activeElement === document.querySelectorAll('#word-lines li')[20]"), `the lines of a word, ${where}: the keys go on with the next line`);
    await b.press("Escape");
    await closed();
    check((await b.js("document.activeElement?.id")) === `word-${word.id}`, `the lines of a word, ${where}: the keys are back on the word`);
    await type("#line-search", "灯台 の");
    await b.js("document.querySelector('#line-search').focus()");
    await b.press("Enter");
    await b.until("!!document.querySelector('#found-lines')", "what a search found");
    check((await lines()).every((line) => line.includes("灯台") && line.includes("の")), `a search, ${where}: every line has all of it`);
    await b.js("document.querySelector('#find-line').scrollIntoView()");
    await wait(150);
    if (shots) await b.picture(`${shots}/line-search-${width}-${dark ? "dark" : "light"}.png`);
    await keepsTheRules(`a search, ${where}`);
    await readable(`a search, ${where}`);
  }
  await b.view(1440, 900);
  await type("#line-search", "ない言葉");
  await click("#line-search-go");
  await says("No kept line has that", "#lines-found");
  await type("#line-search", "");
  await click("#line-search-go");
  await says("Type a word", "#lines-found");
  await type("#line-search", "の");
  await click("#line-search-go");
  await b.until("!!document.querySelector('#found-lines-more')", "a button for more");
  while (await b.js("!!document.querySelector('#found-lines-more')")) {
    const had = await b.js("document.querySelectorAll('#found-lines li').length");
    await click("#found-lines-more");
    await b.until(`document.querySelectorAll('#found-lines li').length > ${had}`, "the next page");
    await wait(50);
  }
  check(JSON.stringify(await lines()) === JSON.stringify(many.found.map((line) => line.text)), "a search: page after page gives every line once", [(await lines()).length, many.lines]);
  // A title in a line leads to its page, also out of the dialog.
  await click(`#word-${word.id}`);
  await b.until("!!document.querySelector('dialog #word-lines a')", "a title in the dialog");
  await click("dialog #word-lines a");
  await b.until("location.pathname === '/shelf' && !document.querySelector('dialog')", "the page of the title");
}
await b.open(`${site.url}/charts?show=words&range=day`);
check(!(await b.js("document.querySelector('.chart')")), "Words, day: no chart of a single day");
// Before anything was read, there is a sentence and no zero.
await b.open(`${site.url}/charts?show=words&range=month&day=2025-01-10`);
await says("No Words in This Period");
await keepsTheRules("Words, a month without any");
// Every kanji: a view of its own, for the same periods.
{
  const LEVELS = [["well_known", "k4", "Known Well"], ["known", "k3", "Known"], ["studied", "k2", "Studied"], ["new", "k1", "Not Studied Yet"], ["not_in_anki", "k0", "Not in Anki"]];
  const kanji = await ask("/kanji");
  const time = await ask("/stats/kanji?by=day&from=2026-12-01&to=2026-12-31");
  const first = time.rows.find((row) => row.joyo !== null);
  const change = kanji.joyo.known - first.joyo;
  const sum = (key) => kanji.groups.reduce((all, group) => all + [...group.levels[key]].length, 0);
  await b.open(`${site.url}/charts?show=kanji`);
  check((await text("#period")) === "All Time", "Kanji: opens on all of the time", await text("#period"));
  await b.open(`${site.url}/charts?show=kanji&day=2026-12-18`);
  check((await text("#period")) === "December 2026", "Kanji: a day that was chosen keeps its month", await text("#period"));
  // A month in which little changes is a line near the top, and not one on the floor.
  for (const [path, id] of [["show=kanji&range=month", "kanji-known"], ["range=month", "known"], ["show=words&range=month", "word-density"]]) {
    await b.open(`${site.url}/charts?${path}`);
    check((await b.js(`document.querySelector("#${id} .axis span").innerText`)) === "0", `${path}: the line of ${id} is measured from 0`);
  }
  await b.open(`${site.url}/charts?show=kanji&range=month`);
  await has("Kanji", [
    ["joyo.known", kanji.joyo.known, `${num(kanji.joyo.known)} of the 2,136 jōyō kanji known, ${change > 0 ? `+${change}` : change < 0 ? `−${-change}` : "0"} since 1 Dec.`],
    ...LEVELS.map(([key, , name]) => [key, sum(key), `${name} ${num(sum(key))}`]),
    ...kanji.groups.map((group) => [group.name, group.known, `${group.name} ${num(group.known)} of ${num(group.kanji)} known`]),
    ...kanji.read.not_in_anki.slice(0, 18).map((one) => [one.kanji, one.times, `${one.kanji} ${num(one.times)} times in ${one.titles.length} title`]),
  ]);
  // Seed has no ō. With its macron, the line of one would stand next to the letter.
  check(await b.js("[...document.fonts].every((face) => face.family !== 'Seed' || !/U\\+304\\b/i.test(face.unicodeRange))"), "Kanji: the ō of jōyō is one letter of another font");
  check(kanji.joyo.known === kanji.groups.filter((group) => group.key !== "rest").reduce((all, group) => all + group.known, 0), "Kanji: the grades add up to the jōyō kanji");
  check(kanji.joyo.known === time.rows.findLast((row) => row.joyo !== null).joyo, "Kanji: the last day has as many as there are now", [kanji.joyo.known, time.rows.findLast((row) => row.joyo !== null).joyo]);
  check((await b.js("document.querySelectorAll('.wall-of .kan').length")) === kanji.groups.reduce((all, group) => all + group.kanji, 0), "Kanji: each one is on the page");
  for (const by of ["jlpt", "common", "grade"]) {
    await click(`#by-${by}`);
    const sent = await ask(`/kanji?by=${by}`);
    await b.until(`document.querySelector("#wall-${sent.groups[0].key}") && document.querySelector("#by-${by}").checked`, `the kanji by ${by}`);
    const wrong = await b.js(`(${JSON.stringify(sent.groups)}).flatMap((group) => {
      const cells = [...document.querySelectorAll("#wall-" + group.key + " .kan")];
      const levels = new Map(${JSON.stringify(LEVELS)}.flatMap(([key, name]) => [...group.levels[key]].map((kanji) => [kanji, name])));
      return cells.map((cell) => cell.innerText).join("") === group.all && cells.every((cell) => cell.classList.contains(levels.get(cell.innerText))) ? [] : [group.key];
    })`);
    check(!wrong.length, `Kanji, ${by}: in the order of the list, and each in its shade`, wrong);
    check((await b.js("location.search")).includes(`by=${by}`) === (by !== "grade"), `Kanji: the address says ${by}`);
    const credit = await text(".credit");
    check(by === "jlpt" ? /Jonathan Waller.*Creative Commons BY/s.test(credit) : /KANJIDIC2.*CC BY-SA 4\.0/s.test(credit), `Kanji, ${by}: says where the list is from`, credit);
  }
  // With the keys: one stop for each group, and the arrows inside it.
  await b.js("document.querySelector('#wall-grade1').focus()");
  const active = () => b.js("document.getElementById(document.activeElement.getAttribute('aria-activedescendant'))?.getAttribute('aria-label')");
  const grade1 = [...kanji.groups[0].all];
  await b.press("ArrowRight");
  check((await active()).startsWith(`${grade1[1]}, `), "Kanji: the right arrow goes to the next one", await active());
  await b.press("ArrowDown");
  const below = await b.js("(() => { const cells = [...document.querySelectorAll('#wall-grade1 .kan')]; return cells[1 + cells.findIndex((cell) => cell.offsetTop > cells[0].offsetTop)].innerText; })()");
  check((await active()).startsWith(`${below}, `), "Kanji: the down arrow goes to the one below", [await active(), below]);
  await b.press("Home");
  await b.press("ArrowUp");
  check((await active()).startsWith(`${grade1[0]}, `), "Kanji: there is nothing above the first row");
  await b.press("End");
  check((await active()).startsWith(`${grade1.at(-1)}, `), "Kanji: End goes to the last one");
  await b.press("Home");
  await b.press("Enter");
  await b.until("document.querySelector('dialog[open]')", "the kanji");
  const one = await ask(`/kanji/${encodeURIComponent(grade1[0])}`);
  const inDialog = (await text("dialog")).replace(/\s+/g, " ");
  for (const [what, words] of [["the kanji", grade1[0]], ["its level", LEVELS.find(([key]) => key === one.level)[2]], ["its grade", "School grade 1, JLPT N5, number 2 by how common it is."], ["how many words", `${num(one.words_in_all)} Words? With It`], ...one.words.map(({ word }) => [word, word])]) {
    check(new RegExp(words.replaceAll(".", "\\.")).test(inDialog), `A kanji: ${what}`, `“${words}” isn’t in “${inDialog.slice(0, 200)}”`);
  }
  check(!one.known_since || inDialog.includes("Known since"), "A kanji: since when it is known", inDialog.slice(0, 200));
  await b.press("Escape");
  await closed();
  check((await b.js("document.activeElement.id")) === "wall-grade1", "Kanji: the focus is back where it was", await b.js("document.activeElement.id"));
  // The one with the most in it, in every size and both looks.
  const [most] = kanji.read.not_in_anki;
  const rich = [...kanji.groups[1].levels.well_known][3];
  for (const [width, height] of SIZES) for (const dark of [false, true]) {
    await b.view(width, height, { dark, scale: width < 700 && shots ? 2 : 1 });
    await b.open(`${site.url}/charts?show=kanji`);
    if (width < 700) check((await b.js("document.querySelectorAll('.kanji-group[open]').length")) === 1, `Kanji ${width}: one group is open`);
    else check((await b.js("document.querySelectorAll('.kanji-group:not([open])').length")) === 0, `Kanji ${width}: every group is open`);
    const small = await b.js(`Math.min(...[...document.querySelectorAll(".wall-of .kan")].flatMap((cell) => Object.values((({ width, height }) => ({ width, height }))(cell.getBoundingClientRect()))))`);
    check(small >= (width < 700 ? 43.9 : 36), `Kanji ${width}: each is as large as a finger or a pointer needs`, small);
    await b.js(`document.querySelector("#group-grade2").open = true`);
    await b.until("document.querySelector('#wall-grade2')", "the second grade");
    await b.js(`[...document.querySelectorAll("#wall-grade2 .kan")].find((cell) => cell.innerText === "${rich}").click()`);
    await b.until("document.querySelector('dialog[open]')", "the kanji");
    await keepsTheRules(`a kanji ${width} ${dark ? "dark" : "light"}`);
    if (shots) await b.picture(`${shots}/one-kanji-${width}-${dark ? "dark" : "light"}.png`);
    // All of it at once, or its lower edge lies over a word.
    await b.view(width, 2400, { dark });
    await wait(150);
    await readable(`a kanji ${width} ${dark ? "dark" : "light"}`);
    await click("#dialog-close");
    await closed();
    await click(`#met-${most.kanji}`);
    await b.until("document.querySelector('dialog[open]')", "a kanji without a card");
    const said = (await text("dialog")).replace(/\s+/g, " ");
    check(said.includes("It is on none of your cards.") && said.includes(`Read ${num(most.times)} Times`), `a kanji on no card ${width}`, said);
    await keepsTheRules(`a kanji on no card ${width}`);
    await click("#dialog-close");
    await closed();
  }
  await b.view(1440, 900);
  // What they fold stays folded when the page is drawn again.
  await b.open(`${site.url}/charts?show=kanji`);
  await click("#group-grade1 summary");
  await click("#range-year");
  await b.until("document.querySelector('#period').innerText === '2026'", "the year");
  check((await b.js("[document.querySelector('#group-grade1').open, document.querySelector('#group-grade2').open].join()")) === "false,true", "Kanji: a group that was folded stays so");
  await b.js("document.querySelector('#kanji-known-plot').focus()");
  check((await b.js("document.querySelector('#kanji-known-plot').getAttribute('aria-valuetext')"))?.length > 5, "Kanji: the arrow keys read the chart");
  await click("#kanji-known-flip");
  check((await text("#kanji-known thead")).replace(/\s+/g, " ").trim() === "Week Jōyō Kanji All Kanji Change", "Kanji: the table has its columns", await text("#kanji-known thead"));
  await keepsTheRules("Kanji, with its table");
  await b.open(`${site.url}/charts?show=kanji&range=day`);
  check(!(await b.js("document.querySelector('.chart')")) && (await b.js("!!document.querySelector('#wall-grade1')")), "Kanji, day: no chart of a single day, and the kanji are there");
  await b.open(`${site.url}/charts?show=kanji&range=month&day=2025-03-10`);
  await says("No Kanji Known Yet");
  await keepsTheRules("Kanji, before the first review");
  // Which field has the word.
  await b.open(`${site.url}/settings`);
  await click("#note-types summary");
  const { note_types: types } = await ask("/anki/note-types");
  await has("Settings, note types", types.map((kind) => [kind.name, kind.field, `${kind.name} ${num(kind.notes)} notes`]));
  await says("Such as 灯台, 潮風, 面影", "#note-types");
  await says("Its notes add no words.", "#note-types");
  await type("#word-field-11", "1");
  await says("Shows within 15 minutes.", "#note-types");
  check((await ask("/anki/note-types")).note_types[0].field === "Reading", "Settings: another field is chosen");
  await type("#word-field-11", "");
  await b.until("fetch('/api/v1/anki/note-types').then((answer) => answer.json()).then(({ note_types }) => note_types[0].field === null)", "no field");
  check((await ask("/anki/note-types")).note_types[0].field === null, "Settings: no field is chosen");
  await type("#word-field-11", "0");
  await says("Such as 灯台, 潮風, 面影", "#note-types");
  for (const [width, height] of SIZES) {
    await b.view(width, height);
    await b.open(`${site.url}/settings`);
    await click("#note-types summary");
    await keepsTheRules(`Settings, note types ${width}`);
    if (shots) {
      await b.js("document.querySelector('#word-fields').scrollIntoView()");
      await b.picture(`${shots}/note-types-${width}-light.png`);
    }
  }
  await b.view(1440, 900);
}
// Another period, another view and back: neither forgets the other.
await b.open(`${site.url}/charts?show=anki&range=year`);
await b.js("document.querySelector('[name=show][value=study]').click()");
await b.until("document.querySelector('#time') && !location.search.includes('show=')", "the overview");
check((await b.js("location.search")).includes("range=year"), "the overview keeps the period");
await b.open(`${site.url}/charts?show=anki&range=month&day=2026-03-10`);
check(!(await b.js("document.querySelector('#coming')")), "what comes back isn’t in a month that is over");
await b.open(`${site.url}/charts?show=anki&range=day`);
const oneDay = await ask("/stats/anki?from=2026-12-18&to=2026-12-18");
await has("Anki, day", [["cards", oneDay.cards, `${num(oneDay.answers)} answers`], ["retention", oneDay.retention, `${oneDay.retention} of 100`], ["due", oneDay.due, `${oneDay.due} cards came back`]]);
check(!(await b.js("document.querySelector('#retention, #stages, #review-time, #mining')")), "Anki, day: no chart of a single day");

await b.open(`${site.url}/charts?range=day`);
check(!(await b.js("document.querySelector('#speed')")), "Charts, day: no chart of speed for a single day");
await has("Charts, day", [["speed", 10691, "Visual novels: 10,691 an hour"], ["seconds", today.seconds, `${length(today.seconds)} in all`], ["characters", today.characters, num(today.characters)], ["cards", today.cards, num(today.cards)]]);
const hours = (await ask("/days/2026-12-18")).hours;
check(hours.reduce((all, hour) => all + hour.seconds, 0) === today.seconds, "Charts, day: the hours add up to the day");

await b.open(`${site.url}/settings`);
const [{ sources }, { devices }, { decks }] = [await ask("/ingest/status"), await ask("/devices"), await ask("/anki/decks")];
await click("#decks summary");
await has("Settings", [
  ...sources.filter((source) => source.detail).map((source) => [source.source, source.status, source.detail.replace("2026-12-18", "18 Dec")]),
  ["address", site.url, `Apps need no key. The address to enter in them is ${site.url}.`],
  ...devices.filter((device) => !device.revoked_at).map((device) => [`device ${device.name}`, device.last_seen_at, `${device.name} Last seen ${Number(device.last_seen_at.slice(8, 10))} Dec, ${device.last_seen_at.slice(11, 16)}`]),
  ...decks.map((deck) => [`deck ${deck.name}`, deck.cards, `${deck.name.replaceAll("::", " › ")} ${num(deck.cards)} cards`]),
]);

for (const [width, height] of SIZES) {
  await b.view(width, height);
  for (const range of ["day", "week", "month", "year", "all", "day&show=anki", "week&show=anki", "month&show=anki", "year&show=anki", "all&show=anki", "week&show=words", "month&show=words", "year&show=words", "all&show=words", "week&show=kanji", "month&show=kanji", "year&show=kanji", "all&show=kanji"]) {
    await b.open(`${site.url}/charts?range=${range}`);
    const labels = await b.js(`[...document.querySelectorAll(".chart")].map((chart) => {
      const edge = chart.getBoundingClientRect(), places = [...chart.querySelectorAll(".ticks span")].map((tick) => ({ text: tick.innerText, ...tick.getBoundingClientRect().toJSON() }));
      return places.filter((place, i) => place.left < edge.left || place.right > edge.right || (i && place.left < places[i - 1].right + 3) || (i && place.text === places[i - 1].text)).map((place) => place.text);
    }).flat()`);
    check(!labels.length, `Charts, ${range} ${width}: labels that touch, repeat or stick out`, labels);
    check(range.startsWith("day") || (await b.js("document.querySelectorAll('#time .ticks span, #retention .ticks span, #new-words .ticks span, #kanji-known .ticks span').length")) >= 3, `Charts, ${range} ${width}: enough labels`);
  }
}
await b.view(1440, 900);

/* ---------- Habits: the days of a year, the hours of the week, and the bests ---------- */

{
  const habits = await ask("/stats/habits?from=2026-01-01&to=2026-12-31&year=2026");
  const shadeBy = (steps, value) => (value > 0 ? 1 + steps.filter((step) => value >= step).length : 0);
  const shadesOf = (place) => b.js(`[...document.querySelectorAll("${place} .days rect:not(.here)")].map((square) => square.getAttribute("class")).join()`);
  const reading = async (id) => (await b.js(`document.querySelector("#${id}").getAttribute("aria-valuetext")`)).replaceAll("\u00a0", " ");
  const counting = async (what) => {
    await click(`#count-${what}`);
    await b.until(`document.querySelector("#count-${what}")?.checked && document.querySelector("#year-days")?.getAttribute("aria-label").toLowerCase().startsWith("${what}")`, `the ${what} of the year`);
  };
  await b.open(`${site.url}/charts?range=year`);
  for (const [what, key] of [["characters", "characters"], ["cards", "cards"], ["time", "seconds"]]) {
    await counting(what);
    const { days, steps } = habits.year;
    check((await shadesOf("#year")) === days.map((day) => `s${shadeBy(steps[key], day[key])}`).join(), `Habits: a square for each day, in the shade of its ${what}`);
    check((await b.js("document.querySelectorAll('#year .days .reached').length")) === days.filter((day) => day.at_goal.includes(key)).length, `Habits: a dot is a day at the goal for ${what}`);
    check((await b.js("document.querySelectorAll('#year .days .ahead').length")) === 365 - days.length, "Habits: the days to come are points");
    const spread = [1, 2, 3, 4].map((n) => days.filter((day) => shadeBy(steps[key], day[key]) === n).length);
    // Between 50 and 150 cards on every day, as in this log, no four shades fit.
    check(spread.filter((n) => n > 0).length >= (what === "cards" ? 3 : 4), `Habits: the shades of ${what} are used`, spread);
    check(steps[key][1] === steps[key][0] * 2 && steps[key][2] === steps[key][0] * 4, `Habits: each shade of ${what} begins at twice the one before`, steps[key]);
  }
  check(await b.js("location.search.includes('count=time')"), "Habits: the address says what the days show");
  // The same shades as on Today, which were measured there.
  check((await b.js("document.querySelectorAll('#year .shades i.s1, #year .shades i.s2, #year .shades i.s3, #year .shades i.s4:not(.dotted)').length")) === 4, "Habits: the key has all four shades");
  await b.js("document.querySelector('#year-days').focus()");
  await b.press("ArrowUp");
  check((await reading("year-days")).startsWith(`Friday 11 December: ${length(habits.year.days.at(-8).seconds)}`), "Habits: the arrow keys read a day", await reading("year-days"));
  await click("#year-day-before");
  check((await reading("year-days")).startsWith("Thursday 10 December"), "Habits: the buttons go by a day", await reading("year-days"));
  await click("#year-flip");
  check((await b.js("document.querySelectorAll('#year tbody tr').length")) === habits.year.days.length, "Habits: the table has each day");
  check((await text("#year tbody tr")).replace(/\s+/g, " ") === `Friday 18 December ${length(today.seconds)} ${num(today.characters)} ${num(today.cards)} Yes`, "Habits: and its numbers", await text("#year tbody tr"));
  await keepsTheRules("Habits, as a table");
  await click("#year-flip");
  // Pressing a day opens it.
  const spotOf = async (n) => {
    const square = `[...document.querySelectorAll("#year-days rect:not(.here)")].at(${n})`;
    await b.js(`scrollTo(0, ${square}.getBoundingClientRect().top + scrollY - 300)`);
    return b.js(`(({ left, top, width }) => [left + width / 2, top + width / 2])(${square}.getBoundingClientRect())`);
  };
  const press = async ([x, y]) => {
    await b.mouse("mouseMoved", x, y);
    await b.mouse("mousePressed", x, y, 1);
    await b.mouse("mouseReleased", x, y);
  };
  await press(await spotOf(-10));
  await b.until("location.pathname === '/history' && location.search === '?day=2026-12-09'", "a press to open the day");

  // The hours of the week.
  await b.open(`${site.url}/charts?range=year`);
  const { when, bests } = habits;
  const averages = [0, 1, 2, 3, 4, 5, 6].flatMap((day) => when.hours.map((hour) => hour.seconds[day] / when.weekdays[day]));
  check((await shadesOf("#hours")) === averages.map((seconds) => `s${shadeBy(when.steps, seconds)}`).join(), "Habits: an hour of the week is in the shade of its average");
  const inWeek = when.hours.flatMap((hour) => hour.seconds).reduce((all, n) => all + n, 0);
  const inYear = habits.year.days.reduce((all, day) => all + day.seconds, 0);
  check(Math.abs(inWeek - inYear) <= 84, "Habits: the hours add up to the year", [inWeek, inYear]);
  await b.js("document.querySelector('#week-hours').focus()");
  await b.press("Home");
  check((await reading("week-hours")) === "Monday, 04:00 – 05:00: nothing", "Habits: the first hour of the week", await reading("week-hours"));
  await b.press("ArrowDown");
  await b.press("ArrowLeft");
  check((await reading("week-hours")).startsWith("Night to Tuesday, 03:00 – 04:00"), "Habits: an hour after midnight stands with the evening before", await reading("week-hours"));
  const eight = when.hours.find((hour) => hour.hour === 18);
  await b.press("Home");
  for (let i = 0; i < 14; i++) await b.press("ArrowRight");
  check((await reading("week-hours")) === `Monday, 18:00 – 19:00: ${length(eight.seconds[0] / when.weekdays[0])} on average, on ${eight.days[0]} of ${when.weekdays[0]} Mondays`, "Habits: an hour says its average and its days", await reading("week-hours"));
  await click("#hours-flip");
  check((await b.js("[...document.querySelectorAll('#hours tbody th')].map((name) => name.innerText.slice(0, 5)).join()")) === when.hours.map(({ hour }) => `${String(hour).padStart(2, "0")}:00`).join(), "Habits: the table of the hours is in their order");
  await keepsTheRules("Habits, the hours as a table");
  await click("#hours-flip");

  // The bests, each with its date and a way to it.
  const shortDay = (day) => `${Number(day.slice(8))} ${["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][Number(day.slice(5, 7)) - 1]}`;
  const best = (name) => habits.year.days.reduce((most, day) => (day[name] > most[name] ? day : most));
  for (const [name, key] of [["time", "seconds"], ["characters", "characters"], ["cards", "cards"]]) check(bests[name].day === best(key).day && bests[name][key] === best(key)[key], `Habits: the best day for ${name} is that of the squares`, bests[name]);
  await has("Habits, bests", [
    ["session", bests.session.counted, `${shortDay(bests.session.day)}, ${bests.session.start.slice(11, 16)}, ${bests.session.title} ${length(bests.session.counted)}`],
    ["characters", bests.characters.characters, num(bests.characters.characters)],
    ["cards", bests.cards.cards, num(bests.cards.cards)],
    ["week", bests.week.seconds, length(bests.week.seconds)],
    ["month", bests.month.seconds, length(bests.month.seconds)],
  ]);
  const ways = await b.js("[...document.querySelectorAll('.bests a')].map((link) => link.getAttribute('href'))");
  check(ways.join() === [...["session", "time", "characters", "cards"].map((name) => `/history?day=${bests[name].day}`), `/charts?range=week&day=${bests.week.from}`, `/charts?range=month&day=${bests.month.from}`].join(), "Habits: each best leads to its day, week or month", ways);
  for (const [way, seconds] of [[ways[4], bests.week.seconds], [ways[5], bests.month.seconds]]) {
    await b.open(site.url + way);
    check((await text(".whole")).includes(length(seconds)), `Habits: ${way} has the same time`, await text(".whole"));
  }

  // Over all of the time, the years are turned on the chart itself.
  await b.open(`${site.url}/charts?range=all`);
  check((await text("#bests h2")) === "Bests of All Time" && (await text("#year h2")) === "Every Day of 2026", "Habits: over all time, it opens on this year");
  check(await b.js("document.querySelector('#year-after').disabled"), "Habits: there is no year after this one");
  await click("#year-before");
  await says("Every Day of 2025", "#year");
  check((await text("#heard")) === "Every Day of 2025" && (await b.js("document.querySelector('#year-before').disabled && location.search.includes('year=2025')")), "Habits: the first year is said, and nothing is before it");
  const before = (await ask("/stats/habits?year=2025")).year;
  check((await shadesOf("#year")) === before.days.map((day) => `s${shadeBy(before.steps.seconds, day.seconds)}`).join() && before.steps.seconds.join() === habits.year.steps.seconds.join(), "Habits: a shade means the same in every year");
  await b.open(`${site.url}/charts?range=month`);
  check(await b.js("!!document.querySelector('#hours') && !document.querySelector('#year, #bests')"), "Habits: a month has the hours, and no year");
  await b.open(`${site.url}/charts?range=week`);
  check(!(await b.js("document.querySelector('#hours, #year, #bests')")), "Habits: a week is too little");

  // On a phone the year is in halves, a finger reads a day first, and its second tap opens it.
  await b.view(360, 780);
  await b.open(`${site.url}/charts?range=year`);
  check((await b.js("document.querySelectorAll('#year-days svg').length")) === 2 && (await shadesOf("#year")) === habits.year.days.map((day) => `s${shadeBy(habits.year.steps.seconds, day.seconds)}`).join(), "Habits, a phone: two halves with every day");
  const [fingerX, fingerY] = await spotOf(-10);
  const tap = async () => {
    await b.cdp("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: fingerX, y: fingerY }] });
    await b.cdp("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
    await wait(100);
  };
  await tap();
  check((await b.js("location.pathname")) === "/charts" && (await reading("year-days")).startsWith("Wednesday 9 December"), "Habits, a phone: a tap reads the day", await reading("year-days"));
  await tap();
  await b.until("location.pathname === '/history' && location.search === '?day=2026-12-09'", "the second tap to open the day");
  await b.view(1440, 900);
}

/* ---------- Pages of other sites ---------- */

// Whoever can reach Michi may change the log, so their own browser could too, for any page they
// opens. This opens such a page, once from another site and once from another port of the same
// one, and tries everything a page can do.
const sent = [];
const elsewhere = createServer(async (request, answer) => {
  let body = "";
  for await (const part of request) body += part;
  if (request.method === "POST") sent.push([request.headers.origin, body]);
  answer.writeHead(200, { "Content-Type": "text/html" }).end("<title>Elsewhere</title>");
});
await new Promise((ready) => elsewhere.listen(0, "127.0.0.1", ready));
const inside = async () => JSON.stringify(await Promise.all(["/days/2026-12-18", "/goals", "/settings", "/activities", "/ingest/status"].map((path) => fetch(`${site.url}/api/v1${path}`).then((answer) => answer.text()))));
const untouched = await inside();
check(untouched.includes("潮待ち島の郵便屋"), "a program reads without a token");
const tryAll = async (host, server) => {
  b.logs.length = 0;
  await b.cdp("Page.navigate", { url: `http://${host}:${elsewhere.address().port}/` });
  await b.until("document.title === 'Elsewhere'", "the other site to open");
  return b.js(`(async (api, id) => {
    const add = '{"activity":"Reading","minutes":25}', got = {};
    const attempt = (name, path, options) => fetch(api + path, options).then((answer) => (got[name] = answer.type), () => (got[name] = "refused"));
    const upload = new FormData();
    upload.append("file", new Blob(["SQLite format 3\\0"]), "telly-log.sqlite");
    await attempt("reading", "/today");
    await attempt("text", "/entries", { method: "POST", mode: "no-cors", body: add });
    await attempt("upload", "/ingest/telly", { method: "POST", mode: "no-cors", body: upload });
    await attempt("json", "/entries", { method: "POST", headers: { "Content-Type": "application/json" }, body: add });
    await attempt("delete", "/entries/" + id, { method: "DELETE" });
    // A form whose only field makes a JSON body.
    const frame = Object.assign(document.createElement("iframe"), { name: "answer" });
    const form = Object.assign(document.createElement("form"), { action: api + "/entries", method: "post", enctype: "text/plain", target: "answer" });
    form.append(Object.assign(document.createElement("input"), { name: '{"activity":"Reading","minutes":25,"title":"', value: '"}' }));
    document.body.append(frame, form);
    await new Promise((sent) => { frame.onload = sent; form.submit(); });
    // A sandboxed frame hides where it is from: its Origin is null.
    const hidden = Object.assign(document.createElement("iframe"), { sandbox: "allow-scripts" });
    hidden.srcdoc = "<script>fetch(" + JSON.stringify(api + "/entries") + ", { method: 'POST', mode: 'no-cors', body: " + JSON.stringify(add) + " }).finally(() => parent.postMessage('sent', '*'))<" + "/script>";
    await new Promise((sent) => { onmessage = sent; document.body.append(hidden); });
    return got;
  })(${JSON.stringify(`${server}/api/v1`)}, ${JSON.stringify(today.entries[0].id)})`);
};
// First to a server that takes anything, to see that the four that need no permission do arrive.
const own = `http://127.0.0.1:${elsewhere.address().port}`;
await tryAll("localhost", own);
const arrived = sent.map(([origin, body]) => [origin === "null" ? origin : new URL(origin).hostname, body.startsWith("{") ? JSON.parse(body).minutes : "a file"]);
check(JSON.stringify(arrived) === '[["localhost",25],["localhost","a file"],["localhost",25],["null",25]]', "a page can send text, a file, a form, and hide where it is from", arrived);
for (const host of ["127.0.0.1", "localhost"]) {
  const tried = await tryAll(host, site.url);
  // “opaque” is an answer the page can't look into.
  check(JSON.stringify(tried) === JSON.stringify({ reading: "refused", text: "opaque", upload: "opaque", json: "refused", delete: "refused" }), `a page on ${host} can read nothing`, tried);
  await wait(200);
  const told = b.logs.filter((log) => log.includes("status of 403")).length;
  // The browser tells of the first two here. It keeps the answers in frames to itself.
  check(told >= 2, `Michi itself refused what a page on ${host} sent`, b.logs);
  check((await inside()) === untouched, `a page on ${host} changes nothing`);
}
elsewhere.close();
elsewhere.closeAllConnections();
b.logs.length = 0;

/* ---------- With the keys only ---------- */

console.log("");
for (const [name, path] of Object.entries(PAGES)) {
  await b.open(site.url + path);
  const stops = new Set();
  for (let i = 0; i < 120; i++) {
    await b.press("Tab");
    const stop = await b.js(`(() => {
      const element = document.activeElement;
      if (!element || element === document.body) return null;
      element.dataset.stop ??= Math.random();
      const seen = element.matches(".seg input") ? element.nextElementSibling : element;
      const { outlineStyle, outlineWidth } = getComputedStyle(seen), { width, bottom, top } = seen.getBoundingClientRect();
      return { key: element.dataset.stop, name: element.id || element.className, ring: outlineStyle !== "none" && parseFloat(outlineWidth) >= 2, seen: width > 0 && bottom > 0 && top < innerHeight };
    })()`);
    if (!stop || stops.has(stop.key)) break;
    stops.add(stop.key);
    check(stop.ring, `${name}: no focus ring on ${stop.name}`);
    check(stop.seen, `${name}: the focus is off the screen on ${stop.name}`);
  }
  const reachable = await b.js(`[...document.querySelectorAll("a[href], button:not(:disabled), select, input, summary, [tabindex='0']")].filter((element) => element.checkVisibility() && element.tabIndex >= 0 && !(element.type === "radio" && !element.checked)).length`);
  check(stops.size >= reachable, `${name}: Tab reaches everything`, `${stops.size} of ${reachable}`);
  console.log(`${name}: Tab stops at ${stops.size} places, ${reachable} can be used`);
}

/* ---------- Using it ---------- */

// Add time, with a mistake first, then take it away and bring it back.
await b.open(site.url);
await b.js("document.querySelector('#add').focus()");
await b.press("Enter");
await b.until("document.activeElement.id === 'title'", "Add Time to open at the title");
await keepsTheRules("the dialog for time");
await readable("the dialog for time");
await type("#minutes", "2.5");
check((await text("#dialog-error")).includes("Try 25"), "a wrong number of minutes says what to enter");
check(await b.js("document.querySelector('#dialog-ok').disabled"), "a wrong number can’t be sent");
await type("#minutes", "25");
check(!(await b.js("document.querySelector('#dialog-ok').disabled")), "a right number can be sent");
await type("#title", "<img src=x onerror=alert(1)> & co");
await click("#dialog-ok");
await closed();
await says("2 h 35 min of Japanese today");
await says("<img src=x onerror=alert(1)> & co");
await click(".entry .inline-delete");
await says("2 h 10 min of Japanese today");
await says("Deleted <img", "#note");
await click("#note-action");
await says("2 h 35 min of Japanese today");

// Change it.
await click(".entry [id^=edit-]");
await type("#title", "鯨の切手");
const began = await b.js("document.querySelector('#start').value");
await type("#minutes", "35");
const begins = await b.js("document.querySelector('#start').value");
check(Date.parse(began) - Date.parse(begins) === 600000, "time that just ended starts earlier when it gets longer", [began, begins]);
await click("#dialog-ok");
await closed();
await says("2 h 45 min of Japanese today");

// What the server refuses is shown, and nothing that was typed is lost.
await b.js("document.querySelector('#add').focus()");
await click("#add");
await click("dialog summary");
await type("#start", "2026-12-20T10:00");
await click("#dialog-ok");
await says("in the future", "#dialog-error");
check((await b.js("document.querySelector('#minutes').value")) === "25", "a refused form keeps its values");
// The browser notes each refusal. This one was asked for, any other is an error.
const refused = b.logs.findIndex((log) => log.includes("400") && log.endsWith("/api/v1/entries"));
check(refused >= 0, "the server refuses time in the future");
if (refused >= 0) b.logs.splice(refused, 1);
await b.press("Escape");
await closed();
check((await b.js("document.activeElement.id")) === "add", "the focus goes back after a dialog");

// The timer.
await click("#timer");
await click("#dialog-ok");
await closed();
await b.until("!!document.querySelector('#elapsed')", "the timer to run");
await says("– now");
// After an hour its time is longer, and still fits.
await b.view(360, 780);
await b.open(site.url);
await b.js("document.querySelector('#elapsed').textContent = '1:05:33'");
check((await b.js("document.querySelector('#add').getBoundingClientRect().right")) <= 360 - 12 && (await b.sideways()) <= 0, "a timer of over an hour leaves room for Add Time on a small phone");
check((await text(".when .phone")).startsWith("Timer: "), "a phone says what the timer is for", await text(".when"));
await keepsTheRules("the timer on a phone");
await b.view(1440, 900);
await b.open(site.url);
await click("#timer");
await b.until("!document.querySelector('#elapsed')", "the timer to stop");
await says("Added", "#note");
await click(".entry .inline-delete");

// A goal.
await b.open(`${site.url}/goals`);
await click("#goal-daily_minutes-all");
await type("#hours", "25");
check((await text("#dialog-error")).includes("24 hours"), "a goal that is too long says the limit");
await type("#hours", "3");
await click("#dialog-ok");
await closed();
await says("of 3 h today");
await click("#earlier summary");
await says("2 Nov – 17 Dec");
await click("#goal-daily_cards-all");
await click("dialog .push");
await says("Ended the goal", "#note");
check(!(await b.js("!!document.querySelector('#goal-daily_cards-all')")), "an ended goal leaves the page");
await click("#note-action");
await b.until("!!document.querySelector('#goal-daily_cards-all')", "Undo to bring the goal back");

// A goal with an end.
const plansNow = async () => (await ask("/goals")).plans;
const askFor = async (button) => {
  await click(button);
  await b.until("document.querySelector('dialog') && !document.querySelector('.finds.waits')", "the dialog to open, and the titles in it");
};
await askFor("#add-plan");
await type("#plan-kind", "characters");
await type("#target", "0");
check((await text("#dialog-error")).startsWith("Characters need to be a whole number"), "a goal of no characters says what to type", await text("#dialog-error"));
await type("#target", "250,000");
check((await b.js("document.querySelector('#to').value")) === "2027-02-28" && !(await text("#dialog-error")), "a last day is there to begin with", await text("#dialog-error"));
await type("#to", "");
check((await text("#dialog-error")) === "", "a last day that is empty isn't missing before they leave it", await text("#dialog-error"));
await b.js("document.querySelector('#to').dispatchEvent(new FocusEvent('focusout', { bubbles: true }))");
check((await text("#dialog-error")) === "The last day is missing. Choose one.", "a goal with an end needs one", await text("#dialog-error"));
await type("#to", "2026-12-01");
check((await text("#dialog-error")).startsWith("The last day needs to be today"), "an end that is over is refused", await text("#dialog-error"));
await type("#to", "2027-01-11");
await keepsTheRules("the dialog of a goal with an end");
await click("#dialog-ok");
await closed();
const added = (await plansNow()).find((plan) => plan.target === 250000);
check(added?.to === "2027-01-11" && added.from === "2026-12-18", "the goal with an end is there", added);
await says("a day gets there by 11 January 2027.", "#plans");
await click(`#plan-${added.id}`);
await type("#to", "2027-02-01");
await click("#dialog-ok");
await closed();
await says("by 1 February 2027.", "#plans");
await click(`#plan-${added.id}`);
await click("dialog .push");
await says("Deleted the goal", "#note");
check((await plansNow()).length === goals.plans.length, "a goal with an end can be deleted");
await click("#note-action");
await says("by 1 February 2027.", "#plans");

// A title to finish: one of the shelf, found by its name, and one to come.
{
  const camp = known.find((title) => title.title === "Hitsuji Toge");
  const done = known.find((title) => title.status === "finished");
  const { goal: goalBefore } = await ask("/today");
  const of = async (id) => (await plansNow()).find((plan) => plan.title_id === id);
  await askFor("#add-plan");
  check((await b.js("document.querySelector('#plan-kind').value")) === "title", "a title is what comes first");
  await click("#dialog-ok");
  check((await text("#dialog-error")).startsWith("Choose a title first"), "without a title it says to choose one", await text("#dialog-error"));
  await type("#plan-title", done.title.toLowerCase());
  check(await b.js(`document.querySelector('#pick-${done.id}').disabled`) && (await text(".finds")).includes("Finished"), "a finished title can't be chosen, and says why", await text(".finds"));
  await type("#plan-title", "HITSUJI");
  await b.js(`document.querySelector('#pick-${camp.id}').click()`);
  check((await b.js("[...document.querySelectorAll('#length-unit option')].map((option) => option.value).join()")) === "episodes,minutes", "a show has episodes or hours");
  await type("#length", "x");
  check((await text("#dialog-error")).startsWith("Episodes need to be a whole number"), "a wrong length says what to type", await text("#dialog-error"));
  await type("#length", "");
  check((await text("#dialog-error")).startsWith("How long is it?"), "a length that is missing is asked for", await text("#dialog-error"));
  await type("#length", "4,000");
  await type("#to", "2027-03-03");
  for (const [width, height] of [[360, 780], [1440, 900]]) {
    await b.view(width, height);
    await keepsTheRules(`the dialog of a title to finish at ${width}`);
    await readable(`the dialog of a title to finish at ${width}`);
  }
  await click("#dialog-ok");
  await closed();
  const plan = await of(camp.id);
  check(plan?.unit === "episodes" && plan.target === 4000 && plan.to === "2027-03-03", "the show has a goal in episodes", plan);
  await says(plan.text, "#plans");

  await askFor("#add-plan");
  await type("#plan-title", "hitsuji");
  check((await text(".finds")).includes("Has a goal by 3 Mar 2027"), "a title with a goal says so", await text(".finds"));
  await type("#plan-title", "C");
  await type("#plan-title", "CLANNAD");
  await says("Not started yet", ".finds");
  await type("#length", "900,000");
  await type("#plan-title", "CLANNAD 2");
  check((await b.js("document.querySelector('#length').value")) === "900,000" && (await b.js("document.querySelector('#jiten').href")).endsWith("CLANNAD%202"), "a longer name keeps the length");
  await type("#to", "2027-03-03");
  await keepsTheRules("the dialog of a title to come");
  await click("#dialog-ok");
  await closed();
  const novel = (await plansNow()).find((plan) => plan.title === "CLANNAD 2");
  check(novel?.unit === "characters" && novel.target === 900000 && !novel.started, "a title to come has a goal", novel);
  await b.js(`document.querySelector('#plan-${novel.id}').focus()`);
  await b.press("Enter");
  await b.until("!!document.querySelector('dialog')", "the dialog to open");
  await click("#elsewhere summary");
  await b.until("!document.querySelector('.finds.waits')", "the titles");
  await keepsTheRules("the dialog that changes a title to come");
  await type("#length", "800,000");
  await click("#dialog-ok");
  await closed();
  await says("of 800,000 characters", "#plans");
  await click(`#plan-${novel.id}`);
  await b.until("!!document.querySelector('dialog')", "the dialog to open");
  await click("dialog .push");
  await says("Deleted the goal", "#note");
  await click("#note-action");
  await says("of 800,000 characters", "#plans");

  // Today has their parts, and the goal of the day is what it was.
  for (const [width, height] of [[360, 780], [390, 844], [768, 1024], [1024, 768], [1440, 900]]) {
    await b.view(width, height);
    await b.open(site.url);
    await keepsTheRules(`Today with goals for today at ${width}`);
    await b.js("document.querySelector('#asked').scrollIntoView()");
    await readable(`Today with goals for today at ${width}`);
  }
  const { plans, goal } = await ask("/today");
  const asking = (await plansNow()).filter((plan) => plan.today).map((plan) => plan.id);
  check(asking.length > 2 && plans.map((plan) => plan.id).join() === asking.join(), "Today has every goal that asks for something today", plans.map((plan) => plan.title ?? plan.kind));
  check(goal.target === goalBefore.target && goal.reached === goalBefore.reached, "the goal of the day is what it was", goal);
  const asked = await text("#asked");
  for (const plan of plans) check(asked.includes(num(plan.a_day)) && (!plan.title || asked.includes(plan.title)), `Today has the part of ${plan.title ?? plan.kind}`, asked);

  // Finished, and taken back.
  await b.open(`${site.url}/goals`);
  await click(`#finish-${plan.id}`);
  await says("Finished on", `#plans`);
  check((await of(camp.id)).state === "reached", "a title can be marked as finished");
  await click("#note-action");
  await b.until(`!!document.querySelector('#finish-${plan.id}')`, "Undo to take that back");
  check((await of(camp.id)).state === "open", "Undo takes that back");

  // From its own page: the goal that is there.
  await b.open(`${site.url}/shelf?title=${camp.id}`);
  await askFor("#set-finish");
  check((await b.js("document.querySelector('#length').value")) === "4000", "the page of a title opens its goal");
  await b.press("Escape");
  await closed();
  for (const { id } of (await plansNow()).filter((one) => one.id === plan.id || one.title === "CLANNAD 2")) {
    await b.js(`fetch("/api/v1/plans/${id}", { method: "DELETE" }).then((answer) => answer.status)`);
  }
  await b.open(`${site.url}/shelf?title=${camp.id}`);
  await askFor("#set-finish");
  await type("#length", "30");
  await keepsTheRules("the dialog for a finish date");
  await click("#dialog-ok");
  await closed();
  await says("Added a goal", "#note");
  await b.js(`fetch("/api/v1/plans/${(await of(camp.id)).id}", { method: "DELETE" }).then((answer) => answer.status)`);
  await b.open(`${site.url}/goals`);
}

// Rest days.
await click("#add-rest");
await type("#from", "2027-01-09");
check((await b.js("document.querySelector('#to').value")) === "2027-01-09", "the last day follows the first");
await type("#rest-note", "Hiking");
await keepsTheRules("the dialog of rest days");
await click("#dialog-ok");
await closed();
await says("Hiking", "#rest");
await click("#rest-2027-01-09");
await says("Removed", "#note");
check(!(await text("#rest")).includes("Hiking"), "a rest day can be removed");
await click("#note-action");
await says("Hiking", "#rest");
await click("#rest-2027-01-09");
await b.until("!document.querySelector('#rest').innerText.includes('Hiking')", "the rest day to go");

/* ---------- The recap of a week, and Wrapped ---------- */

const { recaps } = await ask("/recaps?most=9");
await b.open(`${site.url}/goals`);
await partHas("#recap", [
  ["text", recaps[0].text, recaps[0].text],
  ["better.text", recaps[0].better.text, recaps[0].better.text],
  ["best_day", recaps[0].best_day.seconds, `Best day ${length(recaps[0].best_day.seconds)}`],
  ["cards", recaps[0].cards, `Cards ${num(recaps[0].cards)}`],
  ["characters", recaps[0].characters, `Characters ${num(recaps[0].characters)}`],
  ...recaps[0].titles.map((title) => [title.title, title.seconds, length(title.seconds)]),
]);
await b.open(site.url);
check(!(await b.js("document.querySelector('#recap, #wrapped')")), "Today has no recap");
// Text at twice its size, as a phone can have it: long buttons wrap.
for (const width of [390, 360]) {
  await b.view(width, 844);
  for (const path of ["/goals", "/achievements"]) {
    await b.open(site.url + path);
    await b.js("document.documentElement.style.fontSize = '200%'");
    await wait(150);
    check((await b.sideways()) <= 0, `${path} at ${width} with text at 200% fits`, await b.sideways());
  }
}
await b.open(`${site.url}/goals`);
await click("#recaps > summary");
await click("#more-weeks");
await b.until("document.querySelectorAll('.weeks-before > li').length > 8 && document.querySelector('#recaps').open", "more weeks, and the list still open");
await click(".weeks-before > li:nth-child(20) summary");
await says("of Japanese on", ".weeks-before > li:nth-child(20)");
await keepsTheRules("the earlier weeks");

const wrappedYear = await ask("/wrapped?range=year");
const cardNow = () => b.js("document.querySelector('.fact.on').className.match(/is-(\\w+)/)[1]");
const opened = () => b.until("!!document.querySelector('dialog.wrapped .art svg')", "the cards of Wrapped");
/** What can be seen of a card: nothing cut, one card at a time, and a picture that says what it is. */
async function cardIsWhole(where) {
  const found = await b.js(`(() => {
    const card = document.querySelector(".fact.on"), art = card.querySelector(".art"), svg = art.querySelector("svg");
    const window = card.getBoundingClientRect(), place = art.getBoundingClientRect();
    const out = [...svg.children].filter((shape) => { const { left, right, top, bottom } = shape.getBoundingClientRect(); return left < place.left - 9 || right > place.right + 9 || top < place.top - 9 || bottom > place.bottom + 9; }).length;
    const words = [...card.querySelectorAll(".telling p")];
    return { at: Math.round(window.left), shapes: svg.children.length, out, label: svg.getAttribute("aria-label"), wide: words.filter((p) => p.scrollWidth > p.clientWidth + 1).map((p) => p.innerText), tall: card.scrollHeight - card.clientHeight, others: document.querySelectorAll(".fact:not([inert])").length };
  })()`);
  check(found.at === 0 && found.others === 1, `${where}: it stands in the window, and the others can’t be reached`, found);
  check(found.shapes > 0 && !found.out && found.label, `${where}: its picture is whole and has a name`, found);
  check(!found.wide.length && found.tall <= 0, `${where}: nothing is cut`, found);
}
const LANDSCAPE = [844, 390];
for (const [width, height] of [...SIZES, ...WIDE]) for (const dark of [false, true]) {
  await b.view(width, height, { dark });
  await b.open(`${site.url}/goals?wrapped=2026`);
  await opened();
  for (const [i, card] of wrappedYear.cards.entries()) {
    const where = `Wrapped, ${card.kind} ${width} ${dark ? "dark" : "light"}`;
    await b.until(`document.querySelector("#wrapped-count").innerText === "${i + 1} of ${wrappedYear.cards.length}"`, where);
    await wait(120);
    check((await cardNow()) === card.kind, `${where}: the order is that of the API`);
    const shown = (await text(".fact.on .telling")).replace(/\s+/g, " ");
    check(shown.includes(card.big) && shown.includes(card.after), `${where}: the words are those of the API`, shown);
    await cardIsWhole(where);
    await keepsTheRules(where);
    await readable(where);
    if (shots && [1440, 390].includes(width)) await b.picture(`${shots}/wrapped-${i}-${card.kind}-${width}-${dark ? "dark" : "light"}.png`);
    await b.press("ArrowRight");
  }
  await b.press("Escape");
  await closed();
}
check(!(await b.js("location.search")), "closing Wrapped takes it out of the address");
await b.view(...LANDSCAPE);
await b.open(`${site.url}/goals?wrapped=2026`);
await opened();
await keepsTheRules("Wrapped on a phone that lies");

// The ways in, with the longest month there is, and with large text.
for (const [width, height] of SIZES) for (const size of [100, 200]) {
  await b.view(width, height);
  await b.open(`${site.url}/goals`);
  const doors = await b.js(`(() => {
    document.documentElement.style.fontSize = "${size}%";
    return [...document.querySelectorAll(".door b")].map((name, i) => {
      if (i) name.textContent = "September";
      const range = document.createRange();
      range.selectNodeContents(name);
      const door = name.parentElement.getBoundingClientRect(), text = range.getBoundingClientRect();
      return [name.textContent, range.getClientRects().length, text.right <= door.right - 8, Math.round(parseFloat(getComputedStyle(name).fontSize))];
    });
  })()`);
  check(doors.length === 2 && doors.every(([, lines, fits, px]) => lines === 1 && fits && px >= 16), `the ways into Wrapped, ${width}, text at ${size}%: each name on one line`, doors);
}

// Keys, arrows, and a finger.
await b.view(1440, 900);
await b.open(`${site.url}/goals`);
await b.js("document.querySelector('#wrapped-0').focus()");
await b.press("Enter");
await opened();
check((await b.js("document.activeElement.id")) === "wrapped-after", "the arrow to the next card has the focus");
await b.press("End");
check((await cardNow()) === "all" && (await b.js("document.activeElement.id")) === "wrapped-before", "at the last card, the arrow back has it", await b.js("document.activeElement.id"));
await b.press("ArrowRight");
check((await cardNow()) === "all", "there is nothing after the last card");
await b.press("Home");
await click("#wrapped-after");
check((await cardNow()) === wrappedYear.cards[1].kind, "the arrow turns to the next card");
await b.press("Escape");
await closed();
check((await b.js("document.activeElement.id")) === "wrapped-0", "the focus comes back to the way in", await b.js("document.activeElement.id"));
await b.view(390, 844);
await b.open(`${site.url}/goals?wrapped=2026-12`);
await opened();
const finger = async (from, to) => {
  await b.cdp("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: from, y: 400 }] });
  for (let i = 1; i <= 12; i++) {
    await b.cdp("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [{ x: from + ((to - from) * i) / 12, y: 400 }] });
    await wait(12);
  }
  await b.cdp("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
};
for (const [from, to, card] of [[320, 90, 2], [320, 90, 3], [90, 320, 2]]) {
  await finger(from, to);
  await b.until(`document.querySelector("#wrapped-count").innerText.startsWith("${card} of")`, `a swipe to card ${card}`);
  await b.until("Math.round(document.querySelector('.fact.on').getBoundingClientRect().left) === 0", "the card to come to rest");
}
await b.press("Escape");
await closed();

// A picture has no title in it until they say so, and nothing leaves the browser.
await b.view(1440, 900);
await b.open(`${site.url}/goals?wrapped=2026`);
await opened();
for (let i = 0; i < wrappedYear.cards.findIndex((card) => card.hidden); i++) await b.press("ArrowRight");
await b.js("(() => { window.drawn = []; const { fillText, drawImage } = CanvasRenderingContext2D.prototype; Object.assign(CanvasRenderingContext2D.prototype, { fillText(...all) { window.drawn.push(all[0]); fillText.apply(this, all); }, drawImage(...all) { window.drawn.push('a cover'); drawImage.apply(this, all); } }); window.asked = performance.getEntriesByType('resource').length; })()");
await click("#wrapped-save");
const drawnWords = async (part) => {
  await b.until(`window.drawn.includes("Michi")`, "the picture to be drawn");
  await wait(150);
  return (await b.js("window.drawn.splice(0).join(' ')")).includes(part);
};
const secret = wrappedYear.cards.find((card) => card.hidden);
check(!(await b.js("document.querySelector('#show-titles').checked")), "titles are hidden at first");
const plainWords = await b.until("window.drawn.includes('Michi')", "the picture to be drawn").then(() => wait(150)).then(() => b.js("window.drawn.splice(0).join(' ')"));
check(plainWords.includes(secret.hidden.big) && !secret.big.split(" ").some((word) => plainWords.includes(word)) && !plainWords.includes("a cover"), "no title and no cover is in the picture", plainWords);
check((await b.js("[document.querySelector('#to-save').width, document.querySelector('#to-save').height].join()")) === "1080,1350", "the size of the picture");
await keepsTheRules("the dialog to save a picture");
await readable("the dialog to save a picture");
if (shots) await b.picture(`${shots}/wrapped-save-1440-light.png`);
await click("#show-titles");
check(await drawnWords(secret.big.slice(0, 3)), "with the switch on, the title is in it");
await b.js("(() => { const click = HTMLAnchorElement.prototype.click; HTMLAnchorElement.prototype.click = function () { this.download ? (window.saved = [this.download, this.href.slice(0, 5)].join()) : click.call(this); }; })()");
await click("#save-picture");
await b.until("!!window.saved", "the picture to be saved");
check((await b.js("window.saved")) === `michi-2026-so-far-${secret.kind}.png,blob:`, "it is saved from this browser", await b.js("window.saved"));
const left = await b.js("performance.getEntriesByType('resource').slice(window.asked).map((entry) => entry.name).filter((name) => !/\\/cover\\?|\\/assets\\//.test(name))");
check(!left.length, "nothing was sent for it", left);
await b.press("Escape");
await b.until("document.querySelectorAll('dialog').length === 1", "the picture to close and the cards to stay");
await b.press("Escape");
await closed();

// Other times, and one with nothing in it.
await click("#wrapped-other");
await keepsTheRules("the dialog to choose a time");
await type("#wrapped-time", "days");
await type("#from", "2026-12-10");
await type("#to", "2026-12-01");
check((await text("#dialog-error")).includes("before the last one"), "the days are in order");
await type("#to", "2026-12-16");
await click("#dialog-ok");
await opened();
await says("10 – 16 December 2026", ".wrapped-head");
await b.press("Escape");
await closed();
await b.open(`${site.url}/goals?wrapped=2019`);
await says("2019 has no time in it yet. Choose another one.", "#note");
check(!(await b.js("document.querySelector('dialog')")), "a year without time has no cards");
// With movement: the picture of a card builds itself, and never without.
const builds = () => b.js("document.getAnimations().filter((move) => move.animationName === 'build').length");
await b.view(1440, 900, { still: false });
await b.open(`${site.url}/goals?wrapped=2026`);
await opened();
check((await builds()) > 0, "a card builds its picture");
await b.view(1440, 900);
await b.open(`${site.url}/goals?wrapped=2026`);
await opened();
check((await builds()) === 0, "and stands still with reduced motion");
await b.press("Escape");
await closed();
await b.view(1440, 900);

// The time zone. A demo of its own, because it moves the days.
const abroad = await demo();
const there = async (path) => (await fetch(`${abroad.url}/api/v1${path}`)).json();
const places = () => b.js("[...document.querySelectorAll('.place')].map((row) => row.innerText.replaceAll('\\u00a0', ' ').split('\\n').filter(Boolean).join(' | '))");
const find = async (words) => {
  await type("#place", words);
  // A row has its words once it has been drawn.
  await b.js("new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn)))");
  return places();
};
await b.cdp("Emulation.setTimezoneOverride", { timezoneId: "Europe/London" });
await b.view(1440, 900);
await b.open(`${abroad.url}/settings`);
check(!(await b.js("!!document.querySelector('#moved')")), "nothing is said about time zones at home");
check((await text("#time-zone")).trim() === "London, United Kingdom", "the time zone of now is chosen", await text("#time-zone"));
const todayAtHome = await there("/today");
await b.js("document.querySelector('#time-zone').focus()");
await b.press("Enter");
await b.until("document.activeElement.id === 'place' && !!document.querySelector('#place-1 .clock').textContent", "the search to have the focus, and the clocks");
const allPlaces = await places();
check(allPlaces[0] === "London | United Kingdom · In use · This device | 20:00" && allPlaces[1] === "Tokyo | Japan | Sat 05:00", "their own zone and Tokyo come first", allPlaces.slice(0, 3));
check(allPlaces.length > 415, "every time zone is there", allPlaces.length);
await b.js("document.querySelector('#places').scrollTop = 1e6");
await b.until("/\\d\\d:\\d\\d$/.test(document.querySelector('.place:last-child').innerText)", "the clock of the last place");
check(await b.js("document.querySelector('#dialog-ok').disabled"), "the zone in use can't be chosen again");
for (const [words, first] of [["japan", "Tokyo | Japan"], ["osaka", "Tokyo | Japan · Osaka"], ["TOK", "Tokyo"], ["sao paulo", "São Paulo|Sao Paulo"], ["cote d'ivoire", "Abidjan"], ["los angeles", "Los Angeles"], ["usa boston", "New York"], ["boston usa", "New York | United States · Boston"], ["uk", "London"], ["kiev", "Kyiv"], ["mumbai", "Kolkata | India · Mumbai"], ["south korea", "Seoul"], ["samoa", "Apia"], ["utc", "UTC"], ["türkiye", "Istanbul"], ["turkey", "Istanbul"], ["new york", "New York"]]) {
  const [found = "nothing"] = await find(words);
  check(first.split("|").length === 2 && !first.includes(" | ") ? first.split("|").some((name) => found.startsWith(name)) : found.startsWith(first), `“${words}” finds ${first}`, found);
}
await find("xyzzy");
await says("Nothing fits “xyzzy”. Try the country, or a larger city nearby.", "dialog");
await keepsTheRules("the dialog of time zones with nothing in it");
await find("tokyo");
await b.js("document.querySelector('#place').focus()");
await b.press("Enter");
check(await b.js("!!document.querySelector('dialog')") && (await there("/settings")).time_zone === "Europe/London", "the first Enter only chooses");
await says("Today gets shorter. Earlier days stay as they are.", "#zone-effect");
await says("Use Tokyo From Now", "#dialog-ok");
await find("new york");
check((await text("#dialog-ok")) === "Use Time Zone" && (await b.js("document.querySelector('#dialog-ok').disabled")), "another search takes the choice back");
await b.press("ArrowDown");
await says("Today gets longer. Earlier days stay as they are.", "#zone-effect");
await find("lisbon");
await b.press("ArrowDown");
await says("Today and earlier days stay as they are.", "#zone-effect");
// The first one empties the search.
await b.press("Escape");
check((await places()).length > 415, "Escape in the search shows every place again");
await b.press("Escape");
await closed();
check((await b.js("document.activeElement.id")) === "time-zone", "the focus is back on the field");
check((await there("/settings")).time_zone === "Europe/London", "Escape changes nothing");
for (const dark of [false, true]) for (const [width, height] of [[1440, 900], [390, 844], [360, 640]]) {
  await b.view(width, height, { dark, scale: width < 700 ? 2 : 1 });
  await b.open(`${abroad.url}/settings`);
  await b.js("document.querySelector('#day-start').scrollIntoView({ block: 'center' })");
  const name = `${width}-${dark ? "dark" : "light"}`;
  if (shots) await b.picture(`${shots}/zone-field-${name}.png`);
  await click("#time-zone");
  await b.until("document.querySelectorAll('.place').length > 400", "the list");
  if (width < 700) check((await b.js("document.activeElement.id")) === "places", `${name}: no keyboard over the list`);
  await wait(100);
  if (shots) await b.picture(`${shots}/zone-list-${name}.png`);
  await b.js("document.querySelector('#place-1').click()");
  await wait(100);
  if (shots) await b.picture(`${shots}/zone-tokyo-${name}.png`);
  await b.view(width, height, { dark });
  await wait(100);
  await keepsTheRules(`the dialog of time zones, ${name}`);
  await readable(`the dialog of time zones, ${name}`);
  check(await b.js("document.querySelector('dialog').scrollHeight <= document.querySelector('dialog').clientHeight"), `${name}: the dialog fits`);
  await find("ho");
  await wait(100);
  if (shots) await b.picture(`${shots}/zone-search-${name}.png`);
  await b.press("Escape");
  await closed();
}
// There and straight back: as if nothing had been chosen.
await b.view(1440, 900);
await b.open(`${abroad.url}/settings`);
await click("#time-zone");
await click("#place-1");
await click("#dialog-ok");
await closed();
await says("Tokyo, Japan", "#time-zone");
await says("Use London From Now", "#moved");
check((await there("/today")).day === "2026-12-19", "it is the next day in Tokyo");
await click("#time-zone");
await find("london");
await click("#place-0");
await says("Today gets longer.", "#zone-effect");
await click("#dialog-ok");
await closed();
await says("London, United Kingdom", "#time-zone");
const todayAgain = await there("/today");
check(["day", "ends_at", "seconds"].every((key) => todayAgain[key] === todayAtHome[key]) && todayAgain.streak.days === todayAtHome.streak.days, "changed straight back, today is what it was", [todayAgain.day, todayAgain.ends_at]);

// After a flight, this device shows another time.
await b.cdp("Emulation.setTimezoneOverride", { timezoneId: "Asia/Tokyo" });
for (const [width, height] of [[1440, 900], [360, 780]]) {
  await b.view(width, height);
  await b.open(`${abroad.url}/settings`);
  await says("Use Tokyo From Now", "#moved");
  await keepsTheRules(`another time zone, ${width}`);
  if (shots) await b.picture(`${shots}/settings-abroad-${width}-light.png`);
}
await b.view(1440, 900);
const streakBefore = (await there("/today")).streak;
await click("#use-zone");
await says("Today gets shorter. Earlier days stay as they are.", "dialog");
await keepsTheRules("the question before a move");
if (shots) await b.picture(`${shots}/zone-ask-1440-light.png`);
await b.press("Escape");
await closed();
check((await there("/settings")).time_zone === "Europe/London", "it asks before it moves the days");
await click("#use-zone");
await click("#dialog-ok");
await closed();
await b.until("!document.querySelector('#moved')", "Michi to be in Tokyo");
check((await there("/settings")).time_zone === "Asia/Tokyo", "days start by the clock in Tokyo");
const tomorrow = await there("/today");
check(tomorrow.day === "2026-12-19", "20:00 in London is the next morning in Tokyo", tomorrow.day);
check(tomorrow.streak.days === streakBefore.days, "the streak comes along", [streakBefore, tomorrow.streak]);
abroad.stop();
await b.cdp("Emulation.setTimezoneOverride", { timezoneId: "" });

// The days, with the arrow keys.
await b.open(`${site.url}/history`);
await b.js("document.querySelector('#day-2026-12-18').focus()");
await b.press("ArrowUp");
await b.press("ArrowLeft");
await b.press("Enter");
await says("Thursday 10 December");
check((await b.js("document.activeElement.id")) === "day-2026-12-10", "the focus stays on the day");
check((await b.js("location.search")).includes("day=2026-12-10"), "the address has the day");

// The charts: keys, then the pointer, then a table.
await b.open(`${site.url}/charts`);
await b.js("document.querySelector('#time-plot').focus()");
await b.press("ArrowLeft");
const thursday = (await ask("/days/2026-12-17")).seconds;
check((await b.js("document.querySelector('#time-plot').getAttribute('aria-valuetext')")).replaceAll("\u00a0", " ").startsWith(`Thursday 17 December: ${length(thursday)}`), "the arrow keys read a day");
await says(length(thursday), "#time .tip");
if (shots) await b.picture(`${shots}/charts-readout-1440-light.png`);
const SHIFT = 8;
await b.press("ArrowLeft", SHIFT);
await b.press("ArrowLeft", SHIFT);
await b.press("Enter");
await b.until("location.search.includes('from=2026-12-15&to=2026-12-17')", "Enter to zoom in");
await b.until("document.querySelector('#period')?.innerText.includes('15')", "the zoomed charts");
await b.js("document.querySelector('#time-plot').focus()");
await b.press("Escape");
await b.until("!location.search.includes('from=')", "Escape to zoom out");
await b.open(`${site.url}/charts?range=all`);
const plot = await b.js("(({ left, top, width }) => ({ left, top, width }))(document.querySelector('#time-plot').getBoundingClientRect())");
await b.mouse("mouseMoved", plot.left + plot.width * 0.5, plot.top + 80);
await b.mouse("mousePressed", plot.left + plot.width * 0.5, plot.top + 80, 1);
await b.mouse("mouseMoved", plot.left + plot.width * 0.6, plot.top + 90, 1);
check(/^\d+ \w+ \d* ?– \d+ \w+$|^\d+ \w+ – \d+ \w+$/.test((await text("#time .tip")).trim()), "a drag shows its first and last day", await text("#time .tip"));
if (shots) await b.picture(`${shots}/charts-dragging-1440-light.png`);
await b.mouse("mouseReleased", plot.left + plot.width * 0.6, plot.top + 90);
await b.until("location.search.includes('from=')", "a drag to zoom in");
await b.until("document.querySelector('#time h2').innerText === 'Time per Day'", "fewer days to get a bar each");
await click("#zoom-out");
await b.until("document.querySelector('#time h2').innerText === 'Time per Week'", "Zoom Out to go back");
for (const chart of ["time", "characters", "cards", "known"]) {
  await click(`#${chart}-flip`);
  check((await b.js(`document.querySelectorAll('#${chart} tbody tr').length`)) === 81, `the table of ${chart} has a row for each week`, await b.js(`document.querySelectorAll('#${chart} tbody tr').length`));
}

// Reading speed: the keys, the table, another kind, and a time without any news.
await b.open(`${site.url}/charts?range=all`);
await click("#speed-flip");
check((await text("#speed thead")).replace(/\s+/g, " ").trim() === "Week Characters an Hour Trend Read For", "the table of speed has its columns", await text("#speed thead"));
await click("#speed-flip");
await b.js("document.querySelector('#speed-plot').focus()");
check((await b.js("document.querySelector('#speed-plot').getAttribute('aria-valuetext')")).includes("characters an hour, Read for"), "the arrow keys read a speed");
if (shots) await b.picture(`${shots}/speed-readout-1440-light.png`);
await b.js("(() => { const kind = document.querySelector('#speed-kind'); kind.value = kind.options[1].value; kind.dispatchEvent(new Event('change')); })()");
await says("Reading:", "#speed");
check((await b.js("document.activeElement.id")) !== "" && (await b.js("location.search")).includes("kind="), "the address has the kind");
check(!(await text("#speed")).includes("faster"), "nothing is said about a speed that stayed the same");
await b.open(`${site.url}/charts?range=month&day=2025-09-10`);
check((await text("#speed")).includes("characters an hour") && !(await text("#speed")).includes("faster"), "the news isn’t in a month long ago");
await b.open(`${site.url}/charts?from=2026-08-04&to=2026-08-10`);
check(!(await b.js("document.querySelector('#speed, #speed-kind, #speed-titles, #speed-hours')")), "a time without reading has no cards about speed");
await b.open(site.url);
check(!/faster|slower/i.test(await text()), "Today judges no speed");

// The cover and facts of a title, and who they are from.
await b.open(site.url + PAGES.title);
const whole = await ask(`/titles/${most.id}`);
const loaded = (selector) => b.until(`(() => { const picture = document.querySelector(${JSON.stringify(selector)}); return picture?.complete && picture.naturalWidth > 0; })()`, `the picture ${selector}`);
await loaded("#wall img");
check((await b.js("document.querySelector('#wall img').naturalWidth")) === whole.cover.width, "the cover is the large one");
await has("Cover and facts", [
  ["facts.japanese", whole.facts.japanese, whole.facts.japanese],
  ["facts.type", whole.facts.type, `Type ${whole.facts.type}`],
  ["facts.released", whole.facts.released, `Released ${whole.facts.released.slice(0, 4)}`],
  ["facts.genres", whole.facts.genres, whole.facts.genres.join(" ")],
  ["facts.characters", whole.facts.characters, `Length ${num(whole.facts.characters)} characters`],
  ["facts.difficulty", whole.facts.difficulty, `Difficulty ${whole.facts.difficulty.name} ${whole.facts.difficulty.level} of 5`],
  ["the credit for the facts", whole.facts.source, "Facts from Jiten CC BY-SA 4.0"],
  ["the credit for the cover", whole.cover.source, "Cover from VNDB Open Database License"],
]);
check(whole.facts.source.id === "jiten" && whole.cover.source.id === "vndb" && whole.length === whole.facts.characters, "the length is Jiten's, without typing");
check((await b.js("[...document.querySelectorAll('.about a')].every((link) => link.rel === 'noreferrer' && link.target === '_blank' && link.protocol === 'https:')")), "links to other sites don't say where they were followed");
await click("#description-more");
check((await b.js("(({ scrollHeight, clientHeight }) => scrollHeight <= clientHeight + 1)(document.querySelector('#description'))")), "Read More shows all of it");
await click("#description-more");
check((await b.js("(({ scrollHeight, clientHeight }) => scrollHeight > clientHeight + 1)(document.querySelector('#description'))")), "Read Less folds it again");

// Choosing: what was found, a search, a picture of their own, and none.
const camp = known.find((title) => title.title === "Hitsuji Toge");
await b.open(`${site.url}/shelf?title=${camp.id}`);
check((await b.js("document.querySelector('.wall.made p').innerText")) === "Hitsuji Toge", "a cover is made from the title");
await says("2 titles found that could be this one.");
await click("#choose-cover");
await b.until("document.querySelector('#found-tally') && document.querySelector('#found-tally').textContent !== 'Loading…'", "what was found before");
await b.until("document.querySelectorAll('.choice').length === 2", "the suggestions");
await loaded("#take-902222 img");
check((await b.js("document.querySelector('#cover-site').value")) === "jiten", "Jiten is asked first");
check((await text("#take-902222")).replace(/\s+/g, " ") === "ひつじ峠の昼ごはん Anime, 2018" && (await text("#take-966713")).includes("Drama, 2020"), "an anime and a drama with one name, and no length of subtitles", await text(".found"));
for (const [width, dark] of [[1440, false], [1440, true], [390, false], [360, true]]) {
  await b.view(width, 900, { dark });
  await wait(150);
  await keepsTheRules(`the dialog for the cover ${width}`);
  await readable(`the dialog for the cover ${width}`);
  if (shots) await b.picture(`${shots}/choose-cover-${width}-${dark ? "dark" : "light"}.png`);
}
await b.view(1440, 900);
await type("#cover-search", "");
check(await b.js("document.querySelector('#dialog-ok').disabled"), "nothing can't be searched for");
await type("#cover-search", "nobody knows this");
await click("#dialog-ok");
await says("Nothing found.", "dialog");
// A series on Jiten says how many books its length is for.
await type("#cover-search", "渡り鳥の時刻表");
await click("#dialog-ok");
await says("1,831,060 characters in 24 volumes", "dialog");
await keepsTheRules("the dialog with a series");
await type("#cover-search", "Hitsuji Toge");
await click("#dialog-ok");
await b.until("!!document.querySelector('#take-966713')", "both again");
await click("#take-966713");
await closed();
await says("Chose ひつじ峠の昼ごはん.", "#note");
const credits = (await text(".about")).replace(/\s+/g, " ");
check(credits.includes("Facts from Jiten CC BY-SA 4.0 Cover from Jiten") && !credits.includes("Cover from Jiten CC"), "Jiten’s licence is only for the facts", credits);
check(!(await text(".about")).includes("Length") && (await text(".about")).includes("Difficulty"), "a show has no length", await text(".about"));
await keepsTheRules("a show from Jiten");
// Another site can still be better.
await click("#choose-cover");
await b.until("document.querySelector('#found-tally') && document.querySelector('#found-tally').textContent !== 'Loading…'", "what was found before");
await b.until("!!document.querySelector('#cover-search')", "the dialog for another site");
await b.js("document.querySelector('#cover-site').value = 'tvmaze'");
await type("#cover-search", "ひつじ峠");
await click("#dialog-ok");
await b.until("!!document.querySelector('#take-933900')", "what TVmaze found");
await click("#take-933900");
await closed();
await says("Chose Lunch at Sheep Pass.", "#note");
await says("CC BY-SA");
await loaded("#wall img");
if (shots) await b.picture(`${shots}/title-chosen-1440-light.png`);
const send = (selector, name, make) => b.js(`(async () => {
  const blob = await (${make})();
  const files = new DataTransfer();
  files.items.add(new File([blob], ${JSON.stringify(name)}));
  const field = document.querySelector(${JSON.stringify(selector)});
  field.files = files.files;
  field.dispatchEvent(new Event("change"));
})()`);
await click("#choose-cover");
await b.until("document.querySelector('#found-tally') && document.querySelector('#found-tally').textContent !== 'Loading…'", "what was found before");
await b.until("!!document.querySelector('#cover-file')", "the dialog again");
await send("#cover-file", "notes.txt", "async () => new Blob(['no picture'])");
await says("isn’t a JPEG, PNG or WebP picture", "#dialog-error");
const upload = b.logs.findIndex((log) => log.includes("400") && log.endsWith("/cover"));
check(upload >= 0, "the server refuses what is no picture");
if (upload >= 0) b.logs.splice(upload, 1);
await send("#cover-file", "mine.png", "() => new Promise((done) => { const canvas = Object.assign(document.createElement('canvas'), { width: 300, height: 420 }); canvas.getContext('2d').fillRect(0, 0, 300, 420); canvas.toBlob(done); })");
await closed();
await says("This is the cover now.", "#note");
check((await text(".about")).replace(/\s+/g, " ").includes("Facts from TVmaze CC BY-SA"), "only the facts are theirs now", await text(".about"));
check((await ask(`/titles/${camp.id}`)).cover.own, "the cover is their own");
await click("#choose-cover");
await b.until("document.querySelector('#found-tally') && document.querySelector('#found-tally').textContent !== 'Loading…'", "what was found before");
await b.until("!!document.querySelector('#cover-none')", "the dialog once more");
await click("#cover-none");
await closed();
await b.until("!!document.querySelector('#wall .wall.made')", "the cover that is made");
await click("#choose-cover");
await b.until("document.querySelector('#found-tally') && document.querySelector('#found-tally').textContent !== 'Loading…'", "what was found before");
await b.until("!!document.querySelector('#facts-none')", "None of These");
await click("#facts-none");
await closed();
await says("Search for this title");
check(!(await text(".about")).includes("TVmaze"), "nothing of the wrong title is left");

// Undo takes back what was chosen last, and facts can be fixed by hand.
await click("#note-action");
await b.until("document.querySelector('.about').innerText.includes('TVmaze')", "Undo to bring the facts back");
await click("#fix-facts");
await b.until("!!document.querySelector('#fact-english')", "the dialog for the facts");
for (const [width, dark] of [[1440, false], [390, true], [360, false]]) {
  await b.view(width, 900, { dark });
  await wait(150);
  await keepsTheRules(`the dialog for the facts ${width}`);
  await readable(`the dialog for the facts ${width}`);
  if (shots) await b.picture(`${shots}/fix-facts-${width}-${dark ? "dark" : "light"}.png`);
}
await b.view(1440, 900);
await type("#fact-english", "Soup, Slowly");
await type("#fact-type", "Cartoon");
await click("#dialog-ok");
await closed();
await says("Saved the facts.", "#note");
await says("Soup, Slowly", ".naming");
await says("Fixed here: english name, type.", "#own-facts");
await keepsTheRules("a title with facts of theirs");
await click("#note-action");
await b.until("!document.querySelector('#own-facts')", "Undo to take the fixes back");
await click("#fix-facts");
await b.until("!!document.querySelector('#fact-type')", "the dialog for the facts again");
await type("#fact-type", "Cartoon");
await click("#dialog-ok");
await closed();
await says("Fixed here: type.", "#own-facts");
await click("#fix-facts");
await b.until("!!document.querySelector('#facts-reset')", "the way back to the source");
await click("#facts-reset");
await closed();
await b.until("!document.querySelector('#own-facts')", "the facts of the source");

// A cover that is marked is told in words, and shown only when they choose it.
const marked = known.find((title) => title.title === "Kumogaoka Tenmonbu no Wasuremono");
await b.open(`${site.url}/shelf?title=${marked.id}`);
check(!!(await b.js("!!document.querySelector('#wall .wall.made')")), "a marked cover isn't taken by itself");
await b.js("document.querySelector('#choose-cover').focus()");
await click("#choose-cover");
await b.until("document.querySelector('#found-tally') && document.querySelector('#found-tally').textContent !== 'Loading…'", "what was found before");
await says("Its cover is marked as sexual.", "dialog");
check(!(await b.js("!!document.querySelector('.choice img')")), "nor shown");
await b.press("Escape");
await closed();
check((await b.js("document.activeElement.id")) === "choose-cover", "the focus goes back to Choose Cover");

// Titles: search, filter and sort, then the page of one. The entry from above
// has brought another one.
const all = (await ask("/titles")).titles.length;
await b.open(`${site.url}/shelf`);
const listed = () => b.js("[...document.querySelectorAll('.book .name, .other .name')].map((name) => name.textContent)");
const choose = (selector, value) => b.js(`(() => { const list = document.querySelector("${selector}"); list.value = ${JSON.stringify(value)}; list.dispatchEvent(new Event("change", { bubbles: true })); })()`);
await type("#shelf-search", "ｓhiomachijima NO");
check((await listed()).join() === "潮待ち島の郵便屋" && (await text("#tally")).replace(/\s+/g, " ").startsWith(`1 of ${all} titles`), "the search finds a title however it is written", await listed());
check(!(await b.js("location.href")).toLowerCase().includes("shiomachi"), "what is searched for stays out of the address");
await type("#shelf-search", "scarf");
check((await listed()).join() === "竜と編む冬のマフラー", "the search finds a title by its English name", await listed());
await type("#shelf-search", "まふらー");
check((await listed()).join() === "竜と編む冬のマフラー", "and by hiragana in place of katakana", await listed());
await type("#shelf-search", "nothing like it");
await says("No title fits.");
await type("#shelf-search", "");
await click("#status-finished");
await b.until("location.search.includes('status=finished') && document.querySelectorAll('.book').length === 1", "only the finished title");
await click("#status-");
await b.until(`document.querySelectorAll('.book, .other').length === ${all}`, "all titles");
await choose("#shelf-sort", "time");
await b.until("document.querySelectorAll('.book .name')[1].textContent === 'Kumogaoka Tenmonbu no Wasuremono'", "the most time to come first");
check((await b.js("location.search")).includes("sort=time"), "the address has the order");
check((await b.js("document.activeElement === document.body || document.activeElement.id === 'shelf-sort'")), "the focus isn’t somewhere else after sorting");
await b.js("document.querySelector('.book').focus()");
await b.press("Enter");
await b.until("document.querySelector('h1').innerText === '潮待ち島の郵便屋'", "the page of the title");
// Its road: to scale, with the numbers of the API, by keys, pointer and table.
const { sessions: sittings } = await ask(`/titles/${most.id}/sessions?most=1000`);
const reads = async () => (await b.js("document.querySelector('#sittings').getAttribute('aria-valuetext')")).replaceAll("\u00a0", " ");
const saying = (one) => `${one.start.slice(11, 16)}: ${length(one.counted)}, ${num(one.characters)} characters`;
check((await reads()).endsWith(saying(sittings[0])), "The road: it opens on the last sitting", await reads());
const drawn = await b.js(`(() => {
  const share = (kind) => [...document.querySelectorAll("#sittings " + kind)].reduce((sum, piece) => sum + parseFloat(piece.style.width), 0);
  return share("i:not(.ahead)") / (share("i:not(.ahead)") + share(".ahead"));
})()`);
check(Math.abs(drawn - most.characters / most.length) < 0.005, "The road: as long as it is read, to scale", [drawn, most.characters / most.length]);
check((await b.js("document.querySelectorAll('#sittings .today').length")) >= 1, "The road: today has its own colour");
await b.js("document.querySelector('#sittings').focus()");
await b.press("ArrowLeft");
check((await reads()).endsWith(saying(sittings[1])), "The road: the arrow keys go by a sitting", await reads());
await b.press("Home");
check((await reads()).endsWith(saying(sittings.at(-1))), "The road: Home is the first sitting", await reads());
await click("#sitting-after");
check((await reads()).endsWith(saying(sittings.at(-2))) && (await text("#heard")).includes(length(sittings.at(-2).counted)), "The road: the buttons go by a sitting, and it is said", await reads());
const spot = await b.js("(({ left, top, height }) => ({ left, top, height }))(document.querySelector('#sittings .mile').getBoundingClientRect())");
await b.mouse("mouseMoved", spot.left + 1, spot.top + spot.height / 2);
await says(saying(sittings.at(-1)), "#sitting");
await b.mouse("mouseMoved", 5, 5);
await says(saying(sittings.at(-2)), "#sitting");
await click("#road-flip");
const rowsOfTable = () => b.js("document.querySelectorAll('#road tbody tr').length");
await b.until(`document.querySelectorAll('#road tbody tr').length >= ${sittings.filter((one) => one.characters).length}`, "all rows of the table").catch(() => {});
check((await rowsOfTable()) === sittings.filter((one) => one.characters).length, "The road: the table has every sitting", await rowsOfTable());
check((await text("#road tbody tr")).replace(/\s+/g, " ").endsWith(num(sittings.reduce((sum, one) => sum + one.characters, 0))), "The road: and adds them up", await text("#road tbody tr"));
await keepsTheRules("the road as a table");
await click("#road-flip");

await b.js("document.querySelector('#title-time-plot').focus()");
await b.press("ArrowLeft", SHIFT);
await b.press("Enter");
await b.until("location.search.includes('from=') && document.querySelector('#title-time h2').innerText === 'Time per Day'", "a stretch of the title by day");
await keepsTheRules("a stretch of a title");
await click("#zoom-out");
await b.until("document.querySelector('#title-time h2').innerText === 'Time per Week'", "the whole title again");
await click("#title-time-flip");
check((await text("#title-time thead")).replace(/\s+/g, " ").trim() === "Week Time Characters Cards Mined", "the table of a title has its columns", await text("#title-time thead"));
await click("#title-time-flip");
await click("#more-sessions");
await b.until("document.querySelectorAll('.entries .entry').length === 120", "more sessions");

// Its length, and finishing it by mistake.
await click("#set-length");
await keepsTheRules("the dialog for the length");
await readable("the dialog for the length");
check((await b.js("document.querySelector('#length').value")) === "" && (await text("dialog")).includes("Jiten counted 1,800,000. If you set one here, it is used instead.") && !(await text("dialog")).includes("Remove"), "the dialog says what Jiten counted", await text("dialog"));
if (shots) await b.picture(`${shots}/set-length-1440-light.png`);
check(!(await b.js("!!document.querySelector('#jiten')")), "no search on Jiten for what is from there");
await type("#length", "many");
check(await b.js("document.querySelector('#dialog-ok').disabled"), "a length that is no number can’t be sent");
await type("#length", "2,574,570");
await click("#dialog-ok");
await closed();
await says("1,287,285 of 2,574,570 characters read.");
await says("characters, as set here");
check(!(await b.js("document.querySelector('#length-source')")), "what is set wins, and isn't called Jiten's");
await click("#set-length");
await b.js("[...document.querySelectorAll('dialog button')].find((button) => button.innerText.trim() === 'Remove').click()");
await closed();
await says("of 1,800,000 characters read.");
await says("The length is from Jiten.");
await click("#set-length");
await type("#length", "2,574,570");
await click("#dialog-ok");
await closed();
await says("1,287,285 of 2,574,570 characters read.");
await click("#set-status");
await keepsTheRules("the dialog for the status");
await readable("the dialog for the status");
check((await b.js("[document.querySelector('#status').value, document.querySelector('#status-day').value].join()")) === "finished,2026-12-18", "after “in progress” comes “finished”, on the last day");
await type("#status-day", "2026-12-30");
check(await b.js("document.querySelector('#dialog-ok').disabled"), "a day to come can’t be sent");
await type("#status-day", "2026-12-18");
await click("#dialog-ok");
await closed();
await says("Finished on Friday 18 December");
await says("Finished 潮待ち島の郵便屋, reached");
check(!(await text("#standing")).includes("to go") && (await text("#road")).includes("The Whole Road"), "nothing is left of a finished title");
await keepsTheRules("a finished title");
if (shots) for (const [width, dark] of [[1440, false], [1440, true], [390, false], [390, true]]) {
  await b.view(width, 900, { dark });
  await wait(200);
  await b.picture(`${shots}/title-finished-${width}-${dark ? "dark" : "light"}.png`);
}
await b.view(1440, 900);
await click("#set-status");
await choose("#status", "reading");
await click("#dialog-ok");
await closed();
await says("In progress since Friday 18 December");
check(!(await text()).includes("New Milestone"), "a slip takes its milestone with it");
check(!(await ask("/milestones")).reached.some((milestone) => milestone.name === "Finished 潮待ち島の郵便屋"), "and the server knows");

// The same title under another name.
await b.js(`fetch("/api/v1/entries", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ activity: "Reading", title: "しおまち", minutes: 5 }) }).then((answer) => answer.json())`);
await click("#names summary");
await click("#join");
await b.until("document.querySelector('#other')?.options.length > 1", "the other titles");
check((await text("#dialog-error")) === "", "the dialog opens without a complaint");
await choose("#other", await b.js("[...document.querySelectorAll('#other option')].find((option) => option.text.startsWith('しおまち')).value"));
await keepsTheRules("the dialog for joining");
await readable("the dialog for joining");
await click("#dialog-ok");
await closed();
await says("Names (2)");
await says("Joined しおまち.", "#note");
const both = await ask(`/titles/${most.id}`);
check(both.seconds > most.seconds && both.sessions === most.sessions + 1, "the joined title has the time of both");
await says(`Time\n${length(both.seconds)}`);
await keepsTheRules("a title with two names");
if (shots) await b.picture(`${shots}/title-joined-1440-light.png`);
await click("[id^=split-]");
await says("Split off しおまち.", "#note");
await says(`Time\n${length(most.seconds)}`);
await click("#note-action");
await says("Names (2)");
await click("#all-titles");
await b.until("document.querySelector('#shelf-sort')?.value === 'time'", "the list as it was left");
check((await ask("/titles")).titles.length === all, "two names are one title in the list");
// Without a source, the length can be looked for by hand.
await b.open(`${site.url}/shelf?title=${known.find((title) => title.title === "鯨の切手").id}`);
await says("Type in how many characters it has");
await click("#set-length");
check((await b.js("document.querySelector('#jiten').href")) === "https://jiten.moe/decks/media?title=%E9%AF%A8%E3%81%AE%E5%88%87%E6%89%8B", "the link has the title and nothing else");
await keepsTheRules("the dialog for a length nobody knows");
await b.press("Escape");
await closed();
await b.open(`${site.url}/shelf?title=0123456789abcdef`);
await says("There is no title with this ID");
b.logs.splice(0, b.logs.length, ...b.logs.filter((log) => !log.includes("0123456789abcdef")));

// The text of lines: who can read it stands next to the switch.
for (const [width, height] of SIZES) for (const dark of [false, true]) {
  await b.view(width, height, { dark });
  await b.open(`${site.url}/settings#lines`);
  check((await text("#lines-who")) === "Anyone who can open this Michi can read the lines, and they are in its backups.", "Settings says who can read the lines");
  await b.js("document.querySelector('#lines').scrollIntoView({ block: 'center' })");
  await wait(150);
  if (shots) await b.picture(`${shots}/settings-lines-${width}-${dark ? "dark" : "light"}.png`);
}
await b.view(1440, 900);
{
  const before = await ask("/lines");
  const words = async () => JSON.stringify((await ask("/stats/words?by=month&from=2025-06-01&to=2026-12-18")).rows);
  const counted = await words();
  await click("#recount");
  await says("219 lines counted again", "#note");
  await click("#keep-lines");
  await says("New ones aren’t kept any more", "#lines-kept");
  check((await ask("/lines")).lines === before.lines, "switching it off leaves the lines there are");
  await says("Backups made before you delete the text still have it", "#lines");
  await click("#delete-lines");
  await says("can’t be undone", "dialog");
  await keepsTheRules("the dialog to delete the text");
  if (shots) await b.picture(`${shots}/delete-lines-1440-light.png`);
  await b.press("Escape");
  await closed();
  check((await ask("/lines")).lines === before.lines, "Escape deletes nothing");
  await click("#delete-lines");
  await click("#dialog-ok");
  await closed();
  await says("The counts of words stay", "#note");
  check((await ask("/lines")).lines === 0 && (await words()) === counted, "deleting the text leaves the counts");
  check(!(await b.js("document.querySelector('#recount, #delete-lines')")), "without lines there is nothing to count or delete");
  await b.open(`${site.url}/charts?show=words`);
  check(!(await b.js("document.querySelector('#find-line, #to-learn button')")), "without lines there is no search, and no word opens");
  await says("The text of the lines isn’t kept", "#words-past");
}

// Settings that show at once.
await b.open(`${site.url}/settings`);
await says("to Jiten and, if that isn’t enough, to VNDB, TVmaze or Open Library");
check((await text("[aria-label=Sites]")).includes("Jiten"), "Settings names Jiten");
if (shots) for (const [width, dark] of [[1440, false], [390, true]]) {
  await b.view(width, 900, { dark });
  await b.js("document.querySelector('#look-up').closest('section').scrollIntoView({ block: 'center' })");
  await wait(200);
  await b.picture(`${shots}/settings-covers-${width}-${dark ? "dark" : "light"}.png`);
}
await b.view(1440, 900);
await click("#look-up");
await b.until("fetch('/api/v1/settings').then((answer) => answer.json()).then((settings) => settings.look_up === false)", "looking up to be off");
await b.open(`${site.url}/shelf?title=${camp.id}`);
await click("#choose-cover");
await b.until("document.querySelector('#found-tally') && document.querySelector('#found-tally').textContent !== 'Loading…'", "what was found before");
await b.until("!!document.querySelector('#cover-search')", "the dialog with looking up off");
await click("#dialog-ok");
await says("Looking titles up is switched off", "#dialog-error");
b.logs.splice(0, b.logs.length, ...b.logs.filter((log) => !(log.includes("409") && log.endsWith("/suggestions"))));
await b.open(`${site.url}/settings`);
check(!(await b.js("document.querySelector('#look-up').checked")), "the switch stays off");
await click("#look-up");
await click("#look-dark");
check((await b.js("document.documentElement.dataset.theme")) === "dark", "Dark is chosen");
await b.open(site.url);
check((await b.js("document.documentElement.dataset.theme")) === "dark", "Dark stays on the next page");
await b.open(`${site.url}/settings`);
await click("#look-system");
check((await b.js("document.documentElement.dataset.theme")) === "light", "Follow System follows it");
await click("[id^=activity-]");
await type("#name", "");
check(await b.js("document.querySelector('#dialog-ok').disabled"), "an activity needs a name");
await type("#name", "Flashcards");
await click("input[name=colour][value='6']");
await click("#dialog-ok");
await closed();
await says("Flashcards");
await says("Violet");
await click("[id^=archive-]");
await says("Archived Activities (1)");
await click("#archived summary");
await click("#archived [id^=archive-]");
await b.until("!document.querySelector('#archived')", "the activity to come back");
await type("#rollover", "5");
await b.until("fetch('/api/v1/settings').then((answer) => answer.json()).then((settings) => settings.rollover_hour === 5)", "another start of the day");
await click("#decks summary");
await click("#deck-3");
await says("3 Decks (1 Left Out)");
await click("[id^=revoke-]");
await says("can’t be undone", "dialog");
if (shots) await b.picture(`${shots}/revoke-1440-light.png`);
await click("#dialog-ok");
await closed();
await says("Revoked Tokens (2)");

/* ---------- Rows with long names, larger text, years, and nothing at all ---------- */

// The name of the app stays whole: the length and the pencil leave it room.
for (const [width, height] of SIZES) {
  await b.view(width, height);
  for (const path of ["/", "/history?day=2026-12-17", PAGES.title]) {
    await b.open(site.url + path);
    const broken = await b.js(`[...document.querySelectorAll(".entry .what *")].flatMap((element) => [...element.childNodes].filter((node) => node.nodeType === 3 && node.data.includes("GameSentenceMiner")).map((node) => {
      const range = document.createRange(), at = node.data.indexOf("GameSentenceMiner");
      range.setStart(node, at);
      range.setEnd(node, at + "GameSentenceMiner".length);
      return new Set([...range.getClientRects()].map((place) => Math.round(place.top))).size;
    }))`);
    check(broken.length > 0 && broken.every((lines) => lines === 1), `${path} ${width}: “GameSentenceMiner” is on one line`, broken);
  }
}

const years = await demo("--years", "8");
for (const [width, height] of SIZES) for (const path of ["/", "/goals", "/history", "/history?month=2019-02", "/charts?range=year", "/charts?range=all", "/charts?range=all&of=titles", "/charts?range=all&year=2019&count=characters", "/charts?range=all&show=anki", "/charts?range=all&show=words", "/charts?range=all&show=kanji"]) {
  // The other look on every second size: the colours don't depend on the width.
  await b.view(width, height, { dark: width === 768 || width === 360 });
  await b.open(years.url + path);
  await keepsTheRules(`${path} ${width}, nine years`);
  await readable(`${path} ${width}, nine years`);
}
await b.view(1440, 900);
await b.open(`${years.url}/charts?range=all`);
check((await b.js("document.querySelector('[name=of]:checked').value")) === "activities", "titles that are less than half of the time don’t come first");
check(!(await b.js("document.querySelector('.plot .now, .foot, .nowkey')")), "gold is today, and not a whole month");
await b.open(`${years.url}/charts`);
check((await b.js("[...document.querySelectorAll('#time, #characters, #cards')].map((chart) => [chart.querySelectorAll('.plot .now, .foot').length, /Today/.test(chart.querySelector('.legend')?.innerText)].join()).join(' ')")) === "1,true 1,true 1,true", "each chart of days marks today, and its key says so");
check((await b.js("new Set([...document.querySelectorAll('#characters .plot, #cards .plot')].map((plot) => Math.round(plot.getBoundingClientRect().top))).size")) === 1, "two charts next to each other start level");
await b.open(`${years.url}/charts?show=anki`);
check((await b.js("new Set([...document.querySelectorAll('#review-time .plot, #coming .plot')].map((plot) => Math.round(plot.getBoundingClientRect().top))).size")) === 1, "review time and what comes back start level");
for (const [width, height] of SIZES) {
  await b.view(width, height);
  await b.open(`${years.url}/goals?wrapped=all`);
  await opened();
  for (let i = 0; i < (await ask("/wrapped?range=all")).cards.length; i++) {
    const where = `Wrapped of nine years, ${await cardNow()} ${width}`;
    await wait(120);
    await cardIsWhole(where);
    await keepsTheRules(where);
    await b.press("ArrowRight");
  }
}
years.stop();

for (const [width, height] of SIZES) {
  for (const [name, path] of Object.entries(PAGES)) {
    await b.view(width, height);
    await b.open(site.url + path);
    const size = width < 700 ? 130 : 200;
    await b.js(`document.documentElement.style.fontSize = "${size}%"`);
    // The real address is longer than the one of this test.
    if (name === "settings") await b.js("document.querySelector('.address').textContent = 'https://michi.example-tailnet.ts.net'");
    await wait(150);
    if (name === "settings") check(await b.js("document.querySelector('.address').getBoundingClientRect().right <= document.querySelector('#devices').getBoundingClientRect().right"), `${name} ${width}: the address leaves its part`);
    const cut = await b.js(`[...document.querySelectorAll("button, h1, h2, .huge, .figure, .mid, .nav span, #week td:not(.lines), #week th")].filter((element) => element.checkVisibility() && element.scrollWidth > element.clientWidth + 1 && getComputedStyle(element).display !== "inline").map((element) => element.innerText.slice(0, 30))`);
    check((await b.sideways()) <= 0, `${name} ${width}: text at ${size}% scrolls sideways`, await b.sideways());
    check(!cut.length, `${name} ${width}: text at ${size}% is cut`, cut);
  }
}

const empty = await demo("--empty");
await b.view(1440, 900);
for (const [name, path] of Object.entries(PAGES).filter(([name]) => !name.startsWith("title-") && name !== "title")) {
  await b.open(empty.url + path);
  await keepsTheRules(`${name}, empty`);
  if (shots) await b.picture(`${shots}/empty-${name}-1440-light.png`);
}
await b.open(`${empty.url}/goals`);
check(!(await b.js("document.querySelector('#recap, #wrapped')")), "a new database has no recap and no Wrapped");
await b.open(`${empty.url}/settings`);
check(!/token|bot/i.test(await text("#devices")), "without tokens, Settings doesn’t talk about them", await text("#devices"));
await b.open(`${empty.url}/history`);
check(!(await b.js("document.querySelector('.sum')")) && !/longest day/.test(await text("#month-of-days")), "a new database has no rows of zeros in History");
await b.open(`${empty.url}/charts`);
check(!(await b.js("document.querySelector('#speed')")), "a new database has no chart of speed");
await b.open(`${empty.url}/charts?show=anki`);
await says("No Cards Yet");
check(!(await b.js("document.querySelector('.chart')")), "without a collection there is no chart of Anki");
for (const range of ["month", "year", "all"]) {
  await b.open(`${empty.url}/charts?show=words&range=${range}`);
  await says("No Words Yet");
  await keepsTheRules(`words, ${range}, empty`);
  check((await b.js("[document.querySelectorAll('.chart, #word-titles, #word-cards, #to-learn').length, document.querySelectorAll('#words-upload').length].join()")) === "0,1", `a new database has no words, ${range}, and a way to begin`);
}
await b.open(`${empty.url}/charts?show=kanji`);
await says("No Kanji Yet");
await keepsTheRules("kanji, empty");
check(!(await b.js("document.querySelector('.chart, #kanji, #kanji-read')")), "without cards there is no list of kanji");
await b.open(`${empty.url}/charts?show=words`);
// The first file: a few words, and nothing is said about cards.
await sendWords();
await says("4 new words", "#note");
await says("サマーポケッツ", "#word-titles");
await keepsTheRules("words, one file");
check((await ask("/kanji")).read.kanji === 3, "a file for words has its kanji counted too", (await ask("/kanji")).read);
check(!(await b.js("document.querySelector('#word-cards, #to-learn')")), "too few words say nothing about cards");
check((await ask("/titles")).titles.length === 0, "a file for words adds nothing to the log");
if (shots) await b.picture(`${shots}/one-file-words-1440-light.png`);
// The same file again, after switching on that lines are kept: they get their text and count no second time.
{
  const counted = JSON.stringify((await ask("/stats/words")).rows);
  check((await ask("/lines")).keep === false && (await ask("/lines")).lines === 0, "a new database keeps no lines");
  await click("#words-past a");
  await b.until("!!document.querySelector('#keep-lines')", "the switch in Settings");
  check(!(await b.js("document.querySelector('#keep-lines').checked")), "it is off at first");
  await click("#keep-lines");
  await says("None yet", "#lines-kept");
  await keepsTheRules("Settings, no line yet");
  await b.open(`${empty.url}/charts?show=words`);
  await sendWords();
  await says("Added the text of 15 lines", "#note");
  check(JSON.stringify((await ask("/stats/words")).rows) === counted, "no word is counted twice");
  await b.until("!!document.querySelector('#find-line')", "the search");
}
for (const range of ["month", "year", "all"]) {
  await b.open(`${empty.url}/charts?range=${range}`);
  await keepsTheRules(`charts, ${range}, empty`);
  check(!(await b.js("document.querySelector('#year, #hours, #bests')")), `a new database has no habits, ${range}`);
}
// The first evening of all: one dot, and no trend yet.
await b.js(`fetch("/api/v1/entries", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ activity: "Reading", title: "鯨の切手", minutes: 30, characters: 4000 }) })`);
for (const range of ["week", "year", "all"]) {
  await b.open(`${empty.url}/charts?range=${range}`);
  await keepsTheRules(`charts, ${range}, one evening`);
  check((await b.js("[document.querySelectorAll('#speed .faint').length, document.querySelectorAll('#speed .linekey, #speed-hours').length, document.querySelectorAll('#speed-titles li').length].join()")) === "1,0,1", `one evening, ${range}: one dot, one title, no trend`);
  check((await b.js("[document.querySelectorAll('#year .days rect.s2, #year .days rect.s3').length, document.querySelectorAll('#hours, #bests').length].join()")) === (range === "week" ? "0,0" : "1,0"), `one evening, ${range}: its day in the year, and no habit or best yet`);
}
// The one title of that evening: nothing to filter, and no chart of a single day.
await b.open(`${empty.url}/shelf`);
await keepsTheRules("titles, one evening");
check(!(await b.js("document.querySelector('.filters')")), "one title needs no filters");
if (shots) await b.picture(`${shots}/one-evening-shelf-1440-light.png`);
await click(".book");
await b.until("document.querySelector('h1').innerText === '鯨の切手'", "the title of one evening");
await keepsTheRules("a title of one evening");
check(!(await b.js("document.querySelector('.chart')")), "one day has no chart");
if (shots) {
  await b.picture(`${shots}/one-evening-title-1440-light.png`);
  await b.open(`${empty.url}/charts?range=all`);
}
if (shots) {
  await b.view(1440, 2200);
  await b.picture(`${shots}/one-evening-charts-1440-light.png`);
  await b.view(1440, 900);
}
await b.js(`fetch("/api/v1/today").then((answer) => answer.json()).then(({ entries }) => fetch("/api/v1/entries/" + entries[0].id, { method: "DELETE" }))`);
await b.open(empty.url);
await says("Nothing Yet Today");
await says("Start a timer, add time, or open Anki");
await says("Set Daily Goal");
// Days without a title, and one with a title nobody knows.
const put = (body) => b.js(`fetch("/api/v1/entries", { method: "POST", headers: { "Content-Type": "application/json" }, body: ${JSON.stringify(JSON.stringify(body))} }).then((answer) => answer.json()).then(({ id }) => id)`);
/** `title` is on the page without a picture in its place, or there is none. Nothing stands next to the day. */
const alone = async (name, title) => {
  for (const [width, height] of [...SIZES, ...WIDE]) for (const dark of [false, true]) {
    await b.view(width, height, { dark });
    await b.open(empty.url);
    await keepsTheRules(`Today with ${name} ${width}`);
    await b.view(width, Math.max(height, await b.js("document.documentElement.scrollHeight")), { dark });
    await wait(150);
    await readable(`Today with ${name} ${width}`);
    check((await b.js("document.querySelector('#now-title')?.innerText ?? null")) === title, `Today with ${name} ${width}: the title`);
    check(!(await b.js("document.querySelector('#wall').children.length || document.querySelector('#now img, #now .cover')")) && !(await text()).includes("道"), `Today with ${name} ${width}: nothing in place of a cover`);
    await wears(plain, dark ? "dark" : "light", `Today with ${name} ${width}`);
    if (shots) await b.picture(`${shots}/today-${name.replaceAll(" ", "-")}-${width}-${dark ? "dark" : "light"}.png`);
  }
  await b.view(1440, 900);
};
/** Today in every size and both looks. */
const everywhere = async (name, more = () => {}) => {
  for (const [width, height] of [...SIZES, ...WIDE]) for (const dark of [false, true]) {
    await b.view(width, height, { dark });
    await b.open(empty.url);
    await keepsTheRules(`Today with ${name} ${width}`);
    await more(width, height);
    await b.view(width, Math.max(height, await b.js("document.documentElement.scrollHeight")), { dark });
    await wait(150);
    await readable(`Today with ${name} ${width}`);
    if (shots) await b.picture(`${shots}/today-${name.replaceAll(" ", "-")}-${width}-${dark ? "dark" : "light"}.png`);
  }
  await b.view(1440, 900);
};
// A morning: some time this week and none today. The week leads, and what isn't there is said once.
const earlier = await put({ activity: "Anki", start: "2026-12-16T18:00:00Z", end: "2026-12-16T18:35:00Z" });
await everywhere("nothing yet", async (width, height) => {
  // Without what is only for those who hear the page.
  const seen = await b.js("[...document.querySelectorAll('#main .vh')].reduce((text, hidden) => text.replace(hidden.innerText, ''), document.querySelector('#main').innerText.replaceAll('\\u00a0', ' '))");
  const said = seen.match(/nothing yet|not yet|\b0 (today|min)|nothing logged/gi) ?? [];
  check(said.length === 1 && said[0] === "Nothing Yet", `a morning, ${width}: “nothing yet” is said once`, said);
  check((await text("#week .figure [aria-hidden]")).replace(/\s/g, "") === "35min" && (await b.js("!document.querySelector('#day .figure') && parseFloat(getComputedStyle(document.querySelector('#week .figure')).fontSize) > 60")), `a morning, ${width}: the week leads`);
  if (width >= 1440) check((await b.js("document.querySelector('#year').getBoundingClientRect().bottom")) <= height, `a morning, ${width}: the whole day, week and year are in one window`);
  check((await text(".picked .said")).startsWith("Wednesday 16 December: 35 min"), `a morning, ${width}: the year opens on the last day with some time`, await text(".picked .said"));
});
await b.js(`fetch("/api/v1/entries/${earlier}", { method: "DELETE" }).then((answer) => answer.ok)`);
// As much as a day can have.
const wholeDay = await put({ activity: "Study", start: "2026-12-17T04:00:00Z", end: "2026-12-18T04:00:00Z" });
await everywhere("a day of 24 hours", async (width) => {
  check((await text("#week")).includes("24 h"), `24 hours, ${width}: the day is in the week`);
  check(await b.js("[...document.querySelectorAll('#week tbody .lines > div')].every((lane) => [...lane.children].every((line) => line.getBoundingClientRect().right <= lane.getBoundingClientRect().right + 0.5))"), `24 hours, ${width}: every line stays in its lane`);
});
await b.js(`fetch("/api/v1/entries/${wholeDay}", { method: "DELETE" }).then((answer) => answer.ok)`);
await put({ activity: "Anki", minutes: 20 });
await alone("cards alone", null);
for (const path of ["/goals", "/history", "/charts", "/charts?range=day"]) {
  await b.open(empty.url + path);
  check(!/at goal|goal reached|of [\w ]+ reached/i.test((await text()) + (await b.js("[...document.querySelectorAll('[aria-label]')].map((element) => element.getAttribute('aria-label')).join()"))) && !(await b.js("document.querySelector('.tick, .goal-line')")), `${path}: without a goal, no day is said to have reached one`);
}
// An evening of 1 h 50 min makes the longest label of an axis, and a day later today is still empty.
const long = await put({ activity: "Study", start: "2026-12-17T18:00:00Z", end: "2026-12-17T19:50:00Z" });
for (const path of ["/charts", "/goals"]) {
  await b.view(360, 780);
  await b.open(empty.url + path);
  await keepsTheRules(`${path}, a long evening`);
  const axis = await b.js("[...document.querySelectorAll('.axis span')].map((label) => label.innerText.replace(/\\s/g, ' '))");
  check(axis.includes("1.5 h"), `${path}: half an hour on the axis`, axis);
}
await b.js(`fetch("/api/v1/entries/${long}", { method: "DELETE" }).then((answer) => answer.ok)`);
await b.view(1440, 900);
await b.open(empty.url);
check((await b.js("document.querySelectorAll('#week tbody .ic, #days .reached').length")) === 0 && !/goal/.test((await text(".shades")) + (await text("#week")) + (await text("#days-help"))), "without a goal, no day is said to have reached one");
await put({ activity: "Listening", minutes: 30, title: "こたつ通信局" });
await alone("listening", "こたつ通信局");
await put({ activity: "Reading", minutes: 15, title: "誰も知らないとても長い題名の本、その上巻と下巻と外伝をまとめたもの" });
await alone("an unknown book", "誰も知らないとても長い題名の本、その上巻と下巻と外伝をまとめたもの");

// Whatever a cover looks like, the page can be read, and the main button is where it was and
// as strong. Stripes, each as wide as its number, and the shape of the picture.
const COVERS = {
  black: [["#000", 1]], white: [["#fff", 1]], grey: [["#777", 1], ["#aaa", 1]], pale: [["#fdf3f6", 5], ["#f0dde6", 1]],
  red: [["#d00014", 6], ["#fff", 1]], yellow: [["#ffe11a", 1]], skin: [["#f6d5bf", 4], ["#7a4a35", 1]],
  neon: [["#040605", 8], ["#19ff4d", 1]], loud: [["#e6261f", 1], ["#f7cf12", 1], ["#17b84a", 1], ["#1461e0", 1], ["#bd2bd6", 1]],
  wide: [["#1d6fb8", 5], ["#f5a11c", 1]],
};
const buttons = new Set();
for (const [name, stripes] of Object.entries(COVERS)) {
  const status = await b.js(`(async () => {
    const stripes = ${JSON.stringify(stripes)}, all = stripes.reduce((sum, [, share]) => sum + share, 0);
    const canvas = Object.assign(document.createElement("canvas"), { width: ${name === "wide" ? 600 : 300}, height: 420 }), context = canvas.getContext("2d");
    let x = 0;
    for (const [colour, share] of stripes) {
      context.fillStyle = colour;
      context.fillRect(x, 0, canvas.width, 420);
      x += (share / all) * canvas.width;
    }
    const form = new FormData();
    form.append("file", await new Promise((done) => canvas.toBlob(done)), "cover.png");
    const { titles } = await fetch("/api/v1/today").then((answer) => answer.json());
    return (await fetch("/api/v1/titles/" + titles[0].id + "/cover", { method: "PUT", body: form })).status;
  })()`);
  check(status === 200, `a ${name} cover is taken`, status);
  const [title] = (await b.js("fetch('/api/v1/today').then((answer) => answer.json())")).titles;
  for (const [width, height] of SIZES) for (const dark of [false, true]) {
    const where = `Today with a ${name} cover ${width} ${dark ? "dark" : "light"}`;
    await b.view(width, height, { dark });
    await b.open(empty.url);
    await picture("#now img");
    await wears(plain, dark ? "dark" : "light", where);
    const { place, behind, ink } = await b.js("(() => { const button = document.querySelector('#add'), { left, top, width, height } = button.getBoundingClientRect(), style = getComputedStyle(button); return { place: [left, top, width, height].map(Math.round), behind: style.backgroundColor, ink: getComputedStyle(document.body).color }; })()");
    buttons.add(`${width}: ${place}`);
    check(behind === ink, `${where}: the main button is as strong as the text`, [behind, ink]);
    if (name === "wide") check((await b.js("(({ width, height }) => width / height)(document.querySelector('#now img').getBoundingClientRect())")) > 1.4, `${where}: it is whole`);
    if (shots) await b.picture(`${shots}/cover-${name}-${width}-${dark ? "dark" : "light"}.png`);
    await b.view(width, Math.max(height, await b.js("document.documentElement.scrollHeight")), { dark });
    await wait(150);
    await readable(where);
    // Its own page wears it.
    await b.view(width, height, { dark });
    await b.open(`${empty.url}/shelf?title=${title.id}`);
    await picture("#wall img");
    await wears(title, dark ? "dark" : "light", `the page of a title with a ${name} cover ${width}`);
    await keepsTheRules(`the page of a title with a ${name} cover ${width}`);
    await b.view(width, Math.max(height, await b.js("document.documentElement.scrollHeight")), { dark });
    await wait(150);
    await readable(`the page of a title with a ${name} cover ${width}`);
  }
}
check(buttons.size === SIZES.length, "the main button is in the same place on every cover", [...buttons]);
await b.view(1440, 900);
await b.open(`${empty.url}/goals`);
await says("Start with time each day");
check(!b.logs.length, "no errors in the console", b.logs.slice(0, 5));

await b.open(`${site.url}/nothing`);
await says("There is no page at this address");
b.logs.length = 0;

// Going between pages: a cover comes along, they are back where they were, and nothing moves if
// that is what they asked for.
const press = async (selector) => {
  const [x, y] = await b.js(`(() => { const box = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect(); return [box.left + box.width / 2, box.top + Math.min(box.height / 2, 60)]; })()`);
  for (const [kind, held] of [["mouseMoved", 0], ["mousePressed", 1], ["mouseReleased", 0]]) await b.mouse(kind, x, y, held);
};
// Every movement since the last page was opened, also one that is over already.
const watch = () => b.js(`(() => {
  window.movements = new Set();
  const look = () => { for (const one of document.getAnimations()) window.movements.add((one.effect.pseudoElement ?? "") + (one.animationName ?? one.transitionProperty)); requestAnimationFrame(look); };
  look();
})()`);
const moved = async (part) => (await b.js("[...window.movements]")).some((name) => name.includes(part));
for (const [width, height] of [[1440, 900], [390, 844]]) for (const still of [false, true]) {
  const where = `${width} px, ${still ? "reduced motion" : "movement"}`;
  await b.view(width, height, { still });
  await b.open(`${site.url}/shelf`);
  await watch();
  const book = await b.js(`(() => {
    const one = [...document.querySelectorAll(".book")].filter((book) => book.querySelector("img")).at(-1);
    one.scrollIntoView({ block: "center" });
    return one.id;
  })()`);
  await wait(100);
  const before = await b.js("scrollY");
  await press(`#${book}`);
  await b.until("document.querySelector('main .amount')", "the page of the title");
  await wait(500);
  check((await moved("view-transition-group(cover)")) === !still, `${where}: the cover goes from the shelf to its page`);
  check((await b.js("scrollY")) === 0, `${where}: the page of a title begins at its top`);
  await b.js("window.movements.clear(); history.back()");
  await b.until("document.querySelector('.book')", "the shelf again");
  await wait(500);
  check((await moved("view-transition-group(cover)")) === !still, `${where}: and back`);
  check(Math.abs((await b.js("scrollY")) - before) <= 1, `${where}: the shelf is where they left it`, `${before}, then ${await b.js("scrollY")}`);
  check(await b.js("[...document.querySelectorAll('*')].every((one) => !one.style?.viewTransitionName)"), `${where}: no name of a movement stays behind`);
  if (still) check((await b.js("window.movements.size")) === 0, `${where}: nothing moved at all`, await b.js("[...window.movements]"));
}
await b.view(1440, 900);

// However long the answers take, the cover moves, and comes back to the same place. They are held
// back here until the page has said that it is loading, so the speed of this machine doesn't matter.
for (const [width, height] of [[1440, 900], [390, 844]]) {
  const where = `${width} px, answers that take long`;
  await b.view(width, height, { still: false });
  await b.open(`${site.url}/shelf`);
  await watch();
  await b.js(`(() => {
    const ask = window.fetch;
    let gate;
    window.hold = () => { gate = new Promise((open) => (window.release = open)); };
    window.fetch = async (...all) => { await gate; return ask(...all); };
  })()`);
  const book = await b.js(`(() => {
    const one = [...document.querySelectorAll(".book")].filter((book) => book.querySelector("img")).at(-1);
    one.scrollIntoView({ block: "center" });
    return one.id;
  })()`);
  await wait(100);
  const top = () => b.js(`Math.round(document.getElementById("${book}").getBoundingClientRect().top)`);
  const before = await top();
  const moves = () => b.until("[...window.movements].some((name) => name.includes('view-transition-group(cover)'))").then(() => true, () => false);
  /** Goes there with the answers held back, and gives them after two seconds. */
  const slowly = async (go, old, next, way) => {
    await b.js("window.movements.clear(); hold()");
    await go();
    await b.until("document.querySelector('#loading')", "the word that it is loading");
    await wait(2000);
    check(await b.js(`!!document.querySelector("${old}") && !document.querySelector("${next}") && document.querySelector("#note").innerText.trim() === "Loading…"`), `${where}: the old page stays and says it is loading, ${way}`);
    await keepsTheRules(`${where}, ${way}`);
    await b.js("release()");
    check(await moves(), `${where}: the cover moves, ${way}`);
    await b.until(`document.querySelector("${next}") && !document.getAnimations().some((one) => one.effect.pseudoElement?.includes("view-transition"))`, "the next page");
    check(!(await b.js("document.querySelector('#loading')")), `${where}: nothing says loading any more, ${way}`);
  };
  await slowly(() => press(`#${book}`), ".book", "main .amount", "to its page");
  await slowly(() => b.js("history.back()"), "main .amount", ".book", "and back");
  check(Math.abs((await top()) - before) <= 1, `${where}: the cover stands where it stood`, `${before}, then ${await top()}`);
}
await b.view(1440, 900);

// A page asks for everything it needs at once, and for nothing twice or in vain.
{
  await b.open(`${site.url}/`);
  const calls = "performance.getEntriesByType('resource').map((one) => one.name.split('/api/v1')[1]).filter(Boolean)";
  /** What was asked for ahead and no page has taken. */
  const spare = `(async () => {
    const { taken } = await import(document.querySelector("script[src*='/asks.js']").src);
    return ${calls}.filter((path) => taken(path));
  })()`;
  const title = most ? [`/shelf?title=${most.id}`, `/shelf?title=${most.id}&from=2026-12-01&to=2026-12-18&sessions=40`] : [];
  const charts = ["", "?range=day", "?range=week", "?range=year", "?range=all", "?range=all&year=2026", "?from=2026-11-20&to=2026-12-10", "?show=anki", "?show=words", "?show=kanji", "?show=kanji&range=year&by=jlpt"];
  for (const path of ["/", "/?until=2026-12-01", "/shelf", ...title, "/goals", "/achievements", "/history", "/history?day=2026-12-10&month=2026-11", ...charts.map((view) => `/charts${view}`), "/settings"]) {
    await b.open(site.url + path);
    await wait(200);
    const asked = await b.js(calls);
    check(asked.length > 1 && new Set(asked).size === asked.length, `${path}: asks for nothing twice`, asked);
    const left = await b.js(spare);
    check(!left.length, `${path}: asks for nothing in vain`, left);
  }

  // A mouse that rests on a link gets a start. A link to the page they are on does nothing.
  await b.open(`${site.url}/`);
  await wait(200);
  const over = async (link) => {
    const [x, y] = await b.js(`(() => { const box = document.querySelector("${link}").getBoundingClientRect(); return [box.left + box.width / 2, box.top + box.height / 2]; })()`);
    await b.mouse("mouseMoved", x, y);
  };
  const since = async (work) => {
    await b.js("performance.clearResourceTimings()");
    await work();
    await wait(300);
    return b.js(calls);
  };
  const none = await since(() => over(".nav[href='/']"));
  check(!none.length, "a link to the page they are on asks for nothing", none);
  const ahead = await since(() => over(".nav[href='/shelf']"));
  check(ahead.includes("/titles") && ahead.includes("/today"), "a link they rest on is asked for ahead", ahead);
  const then = await since(async () => {
    await click(".nav[href='/shelf']");
    await b.until("document.querySelector('.book')", "the shelf");
  });
  check(!then.includes("/titles"), "and not once more when they press it", then);
  // A change makes it old at once.
  await over(".nav[href='/goals']");
  await wait(300);
  const kept = await b.js(`(async () => {
    const { forget, taken } = await import(document.querySelector("script[src*='/asks.js']").src);
    forget();
    return Boolean(taken("/goals"));
  })()`);
  check(!kept, "what was asked for before a change isn't shown after it");
  await b.mouse("mouseMoved", 1, 1);
}

// A press answers at once, is done once, and is taken back if it couldn't be saved.
{
  await b.view(1440, 900);
  const slowly = (how = "") => b.js(`(() => {
    window.asked = [];
    window.fetch = ((ask) => async (path, options) => { window.asked.push([options?.method ?? "GET", path.replace("/api/v1", "")].join(" ")); await new Promise((done) => setTimeout(done, 400)); ${how} return ask(path, options); })(window.first ??= window.fetch);
  })()`);
  const away = "if (options?.method && options.method !== 'GET') throw new TypeError('no connection');";
  const reads = () => b.js("window.asked.filter((one) => one.startsWith('GET')).length");
  const busy = (id) => b.js(`document.querySelector("${id}").getAttribute("aria-busy") === "true"`);
  const rest = () => b.until("!document.querySelector('[aria-busy]')", "it to be done");
  const sevens = async () => (await ask("/today")).entries.filter((entry) => entry.seconds === 420).map((entry) => entry.id);

  // An arrow counts each press, also before the first month is there.
  await b.open(`${site.url}/history`);
  await slowly();
  for (let i = 0; i < 3; i++) await click("#earlier-months");
  check(await busy("#earlier-months"), "an arrow shows that it was pressed");
  await rest();
  check((await b.js("location.search")) === "?month=2026-09" && (await text("#month-of-days h2")) === "September 2026", "three presses are three months", [await b.js("location.search"), await text("#month-of-days h2")]);
  // The day they choose is marked before its numbers are here, and the month isn't asked for again.
  await b.open(`${site.url}/history?day=2026-12-15`);
  await slowly();
  await click("#day-2026-12-10");
  check((await b.js("document.querySelector('#days [aria-pressed=true]').id")) === "day-2026-12-10", "the chosen day is marked at once");
  await says("10 December", "#one-day");
  check(!(await b.js("window.asked.some((one) => one.includes('/stats/series'))")), "the same month isn't asked for once more", await b.js("window.asked"));

  // Twice Enter is one entry, and its numbers come with the answer.
  await b.open(`${site.url}/`);
  const before = await sevens();
  await slowly();
  await click("#add");
  await type("#minutes", "7");
  await b.js("(() => { const form = document.querySelector('dialog form'); form.requestSubmit(); form.requestSubmit(); })()");
  check(await b.js("document.querySelector('#dialog-ok').disabled"), "the button of a dialog shows that it was pressed");
  await closed();
  check((await reads()) === 0, "what a page shows after a change comes with its answer", await b.js("window.asked"));
  const added = (await sevens()).filter((id) => !before.includes(id));
  check((await b.js("window.asked.filter((one) => one.startsWith('POST')).length")) === 1 && added.length === 1, "pressed twice, time is added once", added);
  const [id] = added;

  // What was saved although its answer got lost isn't added once more, and they hear of it if they typed something else since.
  const lost = "if (options?.method === 'POST') { await ask(path, options); throw new TypeError('the answer is lost'); }";
  const nines = async () => (await ask("/today")).entries.filter((entry) => entry.seconds === 540 || entry.seconds === 660);
  for (const [typed, then] of [["9", "9"], ["9", "11"]]) {
    await b.open(`${site.url}/`);
    await slowly(lost);
    await click("#add");
    await type("#minutes", typed);
    await click("#dialog-ok");
    await says("Michi isn’t answering", "#dialog-error");
    await slowly();
    await type("#minutes", then);
    await click("#dialog-ok");
    await closed();
    const all = await nines();
    check(all.length === 1 && all[0].seconds === 540, `an answer that got lost: ${typed} and then ${then} minutes are one entry`, all.map((entry) => entry.seconds));
    if (then !== typed) await says("It was added the first time already, with 9 min.", "#note");
    for (const entry of all) await b.js(`window.first("/api/v1/entries/${entry.id}", { method: "DELETE" })`);
  }

  // A dialog that couldn't delete stays, with what is wrong, and works the next time.
  await b.open(`${site.url}/`);
  await slowly(away);
  await click(`#edit-${id}`);
  await click("dialog .btn.bad");
  check(await busy("dialog .btn.bad"), "Delete shows that it was pressed");
  await says("Michi isn’t answering", "#dialog-error");
  check((await sevens()).includes(id), "and nothing is gone");
  await slowly();
  await click("dialog .btn.bad");
  await closed();
  await says("Undo", "#note");
  check(!(await sevens()).includes(id), "then it is deleted");
  // Undo stays on offer, too.
  await slowly(away);
  await click("#note-action");
  await says("Michi isn’t answering", "#note");
  await slowly();
  await click("#note-action");
  await b.until(`document.querySelector("#edit-${id}")`, "the entry to be back");
  await b.js(`window.first("/api/v1/entries/${id}", { method: "DELETE" })`);

  // A switch that wasn't saved goes back. Two choices are saved in their order.
  await b.open(`${site.url}/settings`);
  const on = () => b.js("document.querySelector('#look-up').checked");
  const was = await on();
  await slowly(away);
  await click("#look-up");
  check((await on()) !== was, "a switch turns at once");
  await says("Michi isn’t answering", "#note");
  check((await on()) === was, "a switch that wasn't saved goes back", await on());
  await slowly();
  await click("#look-up");
  await click("#look-up");
  await b.until("window.asked.filter((one) => one.startsWith('PATCH')).length === 2", "both to be saved");
  await wait(700);
  check((await on()) === was && (await ask("/settings")).look_up === was, "the last choice is the one that stays");

  // Dialogs open before their lists are here, and say so if those don't come.
  if (most) {
    await b.open(`${site.url}/shelf?title=${most.id}`);
    await b.js("document.querySelector('#names').open = true");
    await slowly();
    await click("#join");
    check(await b.js("document.querySelector('#other').options.length === 1"), "Join opens at once");
    await b.until("document.querySelector('#other').options.length > 1", "the other titles");
    await b.js("document.querySelector('dialog').close()");
    await b.open(`${site.url}/goals`);
    await slowly("throw new TypeError('no connection');");
    await click("#add-plan");
    await says("Loading…", "dialog .finds");
    await keepsTheRules("a goal with an end, before the titles are here");
    await says("Michi isn’t answering", "dialog .finds");
    await b.js("document.querySelector('dialog').close()");
  }
}

// The browser hears only of the files of the font that a page has signs of.
{
  await b.open(`${site.url}/shelf`);
  const [all, missing] = await b.js(`(() => {
    const own = (one) => [...one.childNodes].filter((node) => node.nodeType === 3).map((node) => node.data).join("");
    const bold = [...document.querySelectorAll("#main *")].filter((one) => { const { fontWeight, fontFamily } = getComputedStyle(one); return fontWeight >= 700 && fontFamily.startsWith("Seed"); }).map(own);
    const signs = [...new Set(bold.join(""))].filter((sign) => /[\\u3041-\\u30ff\\u4e00-\\u9fff]/.test(sign));
    const known = new Set([...document.fonts].flatMap((font) => font.unicodeRange.toUpperCase().split(",").flatMap((part) => {
      const [from, to] = part.trim().replace("U+", "").split("-").map((code) => parseInt(code, 16));
      return to - from > 500 ? [] : Array.from({ length: (to || from) - from + 1 }, (_, i) => from + i);
    })));
    return [document.fonts.size, signs.length ? signs.filter((sign) => !known.has(sign.codePointAt(0))) : ["no signs at all"]];
  })()`);
  check(all < 200, "few files of the font on a page", all);
  check(!missing.length, "each sign in bold has its file", missing);
}

// A page that is slow, or never comes, says so where it can be read, also from the page of a title.
for (const [width, height] of [[1440, 900], [390, 844]]) for (const from of ["/shelf", most && `/shelf?title=${most.id}`]) for (const how of ["slow", "down"]) {
  const where = `${width} px, from ${from === "/shelf" ? "the shelf" : "a title"}, ${how}`;
  await b.view(width, height);
  await b.open(site.url + from);
  await b.js(how === "slow"
    ? "window.fetch = ((ask) => async (...all) => { await new Promise((done) => setTimeout(done, 1500)); return ask(...all); })(window.fetch)"
    : "window.fetch = async () => { throw new TypeError('no connection'); }");
  await click("[href='/charts']");
  await says(how === "slow" ? "Loading…" : "Michi isn’t answering");
  check(await b.js(`(() => {
    const line = document.querySelector("${how === "slow" ? "main .sub" : ".problem"}"), box = line.getBoundingClientRect();
    const top = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
    return box.bottom <= innerHeight && (line === top || line.contains(top));
  })()`), `${where}: nothing lies over what it says`);
  await keepsTheRules(where);
  if (shots) await b.picture(`${shots}/${how}-${from === "/shelf" ? "shelf" : "title"}-${width}-light.png`);
  if (how === "slow") await b.until("document.querySelector('.chart')", "the charts after all");
}
b.logs.length = 0;
await b.view(1440, 900);

// A show of which there is only a card isn't on the shelf, but the search finds it, and its page opens.
{
  const at = Date.parse("2026-12-18T12:00:00Z");
  await b.view(1440, 900);
  await b.open(empty.url);
  await b.js(`fetch("/api/v1/ingest/telly", { method: "POST", headers: { "Content-Type": "application/json" }, body: ${JSON.stringify(JSON.stringify({ rows: [{ table: "cards_mined", note_id: at - 1000, show_title: "Hibike! Euphonium", episode: 1, mined_at: at }] }))} }).then((answer) => answer.json())`);
  await b.js(`fetch("/api/v1/entries", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ activity: "Reading", title: "雪国", minutes: 5 }) }).then((answer) => answer.json())`);
  const all = (await ask("/titles")).titles.length;
  await b.open(`${empty.url}/shelf`);
  check((await listed()).length === all && !(await listed()).includes("Hibike! Euphonium"), "a show with only a card isn't on the shelf", await listed());
  check((await text("#tally")).replace(/\s+/g, " ").startsWith(`${all} title`), "nor in the number", await text("#tally"));
  await type("#shelf-search", "euphonium");
  check((await listed()).join() === "Hibike! Euphonium", "the search finds it", await listed());
  await keepsTheRules("a show with only a card, found");
  await b.js("document.querySelector('.book').click()");
  await b.until("document.querySelector('main .amount') && document.querySelector('#page-name').textContent === 'Hibike! Euphonium'", "its page");
  await keepsTheRules("the page of a show with only a card");
}

// A date that is still being typed isn't wrong yet. These are real keys, since a year is 0002 first.
{
  await b.view(1440, 900);
  const digits = async (keys) => {
    const said = [];
    for (const key of keys) {
      const at = { key, code: `Digit${key}`, windowsVirtualKeyCode: key.charCodeAt(0) };
      await b.cdp("Input.dispatchKeyEvent", { type: "keyDown", ...at, text: key });
      await b.cdp("Input.dispatchKeyEvent", { type: "keyUp", ...at });
      said.push(await text("#dialog-error"));
    }
    return said.filter(Boolean);
  };
  const focus = (id) => b.js(`document.getElementById("${id}").focus()`);
  const leaveIt = () => b.js("document.activeElement.blur()");
  const at = (id) => b.js(`document.getElementById("${id}").value`);
  const saysNow = (part) => b.until(`document.querySelector("#dialog-error").textContent.includes("${part}")`).then(() => true, () => false);
  const shut = () => b.js("document.querySelector('dialog[open]').close()");

  await b.open(`${empty.url}/goals`);
  await click("#add-plan");
  await b.until("document.querySelector('#plan-kind')", "the dialog of a goal");
  await b.js("(() => { const kind = document.querySelector('#plan-kind'); kind.value = 'characters'; kind.dispatchEvent(new Event('input', { bubbles: true })); })()");
  await type("#target", "100000");
  check((await text("#dialog-error")) === "", "a last day they haven't come to isn't missing yet", await text("#dialog-error"));
  await focus("to");
  let said = await digits("01312030");
  check((await at("to")) === "2030-01-31" && !said.length, "no error while a last day is typed", [await at("to"), said]);
  await focus("from");
  said = await digits("01312031");
  check(!said.length, "nor while a first day is", said);
  check(await saysNow("before the last one"), "a complete day that is wrong says so without leaving it");
  await leaveIt();
  await focus("from");
  // The browser makes a whole month of a digit when the field is left, but not of nothing.
  for (const type of ["keyDown", "keyUp"]) await b.cdp("Input.dispatchKeyEvent", { type, key: "Backspace", code: "Backspace", windowsVirtualKeyCode: 8 });
  check((await at("from")) === "" && (await text("#dialog-error")) === "", "nor when its month is taken out", [await at("from"), await text("#dialog-error")]);
  await leaveIt();
  check(await saysNow("first day is missing"), "a day that is left half typed says so", await text("#dialog-error"));
  check(await b.js("document.querySelector('#dialog-ok').disabled"), "and can't be sent");
  await shut();

  await b.until("!document.querySelector('dialog')", "the dialog to close");
  await click("#add-rest");
  await b.until("document.querySelector('#rest-note')", "the dialog of rest days");
  await type("#to", "2030-03-10");
  await focus("from");
  // On the way it is 28 March, after the last day.
  await b.js("document.querySelector('#from').value = '2030-02-28'");
  said = await digits("03052030");
  check((await at("from")) === "2030-03-05" && !said.length, "no error while a rest day is typed", [await at("from"), said]);
  check((await at("to")) === "2030-03-10", "the last day they chose stays", await at("to"));
  await shut();

  await b.open(`${empty.url}/`);
  await click("#add");
  await b.until("document.querySelector('dialog #start')", "the dialog to add time");
  await b.js("document.querySelector('dialog details').open = true");
  await focus("start");
  said = await digits("0117");
  check(!said.length, "no error while a start is typed", said);
  await leaveIt();
  check(await saysNow("isn’t complete"), "a start that is left half typed says so");
  await shut();
}

// Without a server, the page stays and says what to do.
await b.open(empty.url);
empty.stop();
await wait(200);
await click("[href='/goals']");
await says("Michi isn’t answering. Check that this device can reach it, then try again.");
if (shots) await b.picture(`${shots}/no-answer-1440-light.png`);

console.log(`\n${tally()}`);
await b.close();
site.stop();
process.exit(problems ? 1 : 0);
