// Wrapped: a month, a year or any days as a handful of cards over the whole
// screen, one fact each. They are turned with the arrow keys, a swipe or the two
// arrows, and each can be saved as a picture. The server writes the words.

import { wrapped } from "./asks.js";
import { addMonths, button, get, h, icon, iconButton, later, monthName, monthStart, pressing, store } from "./kit.js";
import { inJapanese, note, pager } from "./parts.js";
import { field, look, ofDays, open, value } from "./dialogs.js";

/** What draws the pictures. It comes with the first card. */
let art, drawn, paint, together, told;

const still = matchMedia("(prefers-reduced-motion: reduce)");

/* ---------- Colours ---------- */

/** The hue of each card. That of a title wears its cover. */
const HUES = { time: 250, best_day: 155, title: 50, characters: 15, faster: 195, kanji: 90, cards: 330, words: 125, when: 290, streak: 355, finished: 140, all: 65 };

/** Paper, ink, and two tones for the picture: bright papers in the light look,
 * deep ones in the dark. */
function dress(card) {
  const cover = (card.kind === "title" || card.kind === "finished") && card.titles[0].cover && card.titles[0].colours;
  if (cover) {
    const of = ({ ground, ink, fill, track }) => ({ paper: ground, ink, soft: fill, faint: track });
    return { light: of(cover.light), dark: of(cover.dark) };
  }
  const hue = HUES[card.kind] ?? 250;
  const tone = (light, chroma) => `oklch(${light} ${chroma} ${hue})`;
  return {
    light: { paper: tone(0.87, 0.095), ink: tone(0.26, 0.07), soft: tone(0.55, 0.15), faint: tone(0.78, 0.085) },
    dark: { paper: tone(0.29, 0.07), ink: tone(0.95, 0.035), soft: tone(0.66, 0.14), faint: tone(0.4, 0.07) },
  };
}
const wear = (element, { light, dark }) => {
  for (const name of Object.keys(light)) element.style.setProperty(`--${name}`, `light-dark(${light[name]}, ${dark[name]})`);
};

/* ---------- Which time ---------- */

function setAddress(time) {
  const params = new URLSearchParams(location.search);
  time ? params.set("wrapped", time) : params.delete("wrapped");
  history.replaceState(history.state, "", `${location.pathname}${params.size ? `?${params}` : ""}`);
}

/* ---------- A picture to save ---------- */

const fileName = (name, card) => `michi-${name}-${card.kind}`.toLowerCase().replace(/[^a-z0-9]+/g, "-").concat(".png");
const blobOf = (canvas) => new Promise((done) => canvas.toBlob(done, "image/png"));

function save(card, name) {
  let named = false;
  const canvas = h("canvas", { id: "to-save", role: "img", "aria-label": "The picture that is saved" });
  const draw = () => paint(canvas, card, { name, named, colours: dress(card)[document.documentElement.dataset.theme] });
  const file = async () => new File([await blobOf(canvas)], fileName(name, card), { type: "image/png" });
  const canShare = navigator.canShare?.({ files: [new File([""], "a.png", { type: "image/png" })] });
  let ready = draw();
  look({
    title: "Save Picture",
    content: [
      canvas,
      card.hidden && h("label", { class: "switch" }, h("span", {}, "Show titles and covers"),
        h("input", { type: "checkbox", role: "switch", id: "show-titles", onchange: (event) => {
          named = event.target.checked;
          ready = ready.then(draw);
        } })),
      h("p", { class: "sub" }, "The picture stays on this device until you share it."),
      h("div", { class: "row" },
        canShare && button("Share", "upload", async () => {
          await ready;
          // Closing the list of apps isn't a mistake.
          await navigator.share({ files: [await file()] }).catch(() => {});
        }, { id: "share-picture" }),
        button("Save", "picture", async () => {
          await ready;
          const address = URL.createObjectURL(await file());
          h("a", { href: address, download: fileName(name, card) }).click();
          setTimeout(() => URL.revokeObjectURL(address), 60000);
        }, { class: "primary", id: "save-picture" })),
    ],
  });
}

/* ---------- The cards ---------- */

/** So that a long name is as whole on its card as “9 h”. Japanese is twice as wide. */
const sizeOf = (text) => {
  const wide = [...text].reduce((sum, sign) => sum + (sign > "\u2e80" ? 2 : 1), 0);
  return wide <= 7 ? "short" : wide <= 13 ? "mid" : wide <= 30 ? "long" : "longest";
};

/** The letters of its longest word, which has to fit on one line. */
const longestWord = (text) => Math.max(3, ...text.split(/[ \n\u2e80-\uffff]+/).map((word) => word.length));

function cardOf(card) {
  const big = together(card.big);
  const figure = h("div", { class: "art" });
  const section = h("section", { class: `fact is-${card.kind}` },
    h("div", { class: "telling" },
      card.kind !== "all" && h("p", { class: "before" }, card.lead),
      h("p", { class: `big ${sizeOf(big)}`, ...inJapanese(big), style: { "--word": String(longestWord(big)) } }, big),
      h("p", { class: "after" }, together(card.after))),
    figure);
  wear(section, dress(card));
  const size = () => [figure.clientWidth, figure.clientHeight];
  const draw = ([w, tall]) => {
    if (w > 0 && tall > 0) figure.replaceChildren(drawn(art(card, w, tall), w, tall, told(card)));
  };
  return { section, size, draw };
}

/** Opens the cards of a time. `opener` has the focus again afterwards. `ready` is the
 * answer, if it is here already. */
export async function openWrapped(time, opener, ready) {
  if (document.querySelector("dialog.wrapped")) return;
  let answer;
  try {
    [answer, { art, drawn, paint, together, told }] = await Promise.all([ready ?? get(wrapped(time)), later(() => import("./wrapped-art.js"))]);
  } catch (problem) {
    setAddress(null);
    return note(problem.message);
  }
  const { cards } = answer;
  if (!cards.length) {
    setAddress(null);
    return note(`${answer.name} has no time in it yet. Choose another one.`);
  }
  setAddress(time);
  // The last card says whether it still goes on.
  const { day: today } = store.today;
  const name = answer.range !== "all" && answer.from <= today && today <= answer.to ? `${answer.name} so far` : answer.name;
  const all = cards.map(cardOf);
  const count = h("span", { id: "wrapped-count" });
  const said = h("p", { class: "vh", id: "wrapped-said", role: "status" });
  const track = h("div", { class: "track", id: "wrapped-track" }, all.map(({ section }) => section));
  let at = 0;
  /** While the cards glide to the one that was asked for, they pass others. */
  let gliding = 0;
  /** The size of each picture, and the cards that have one. */
  let sizes = [];
  const have = new Set();
  const paintCard = (i) => {
    if (!sizes[i] || have.has(i)) return;
    have.add(i);
    all[i].draw(sizes[i]);
  };
  /** The others, one at a time, while nothing else is to be done. */
  const soon = () => (window.requestIdleCallback ?? setTimeout)(() => {
    const next = all.findIndex((_, i) => !have.has(i));
    if (next < 0 || !dialog.isConnected) return;
    paintCard(next);
    soon();
  });
  const show = (next) => {
    // Those that glide by, and one more for a finger that is quicker.
    for (let i = Math.min(at, next); i <= Math.min(Math.max(at, next) + 1, all.length - 1); i++) paintCard(i);
    at = next;
    wear(dialog, dress(cards[at]));
    all.forEach(({ section }, i) => {
      section.inert = i !== at;
      section.classList.toggle("on", i === at);
    });
    count.textContent = `${at + 1} of ${cards.length}`;
    const { lead, big, after } = cards[at];
    said.textContent = `Card ${at + 1} of ${cards.length}. ${lead} ${big} ${after}`;
    const [before, onward] = turns.querySelectorAll("button");
    const had = [before, onward].includes(document.activeElement);
    before.disabled = at === 0;
    onward.disabled = at === cards.length - 1;
    // The last arrow has nowhere left to go: the other one has.
    if (had && !turns.contains(document.activeElement?.closest("button:enabled"))) (onward.disabled ? before : onward).focus();
  };
  const turn = (next) => {
    if (next < 0 || next >= cards.length) return;
    const smooth = !still.matches;
    clearTimeout(gliding);
    gliding = setTimeout(() => (gliding = 0), smooth ? 700 : 80);
    show(next);
    track.scrollTo({ left: next * track.clientWidth, behavior: smooth ? "smooth" : "instant" });
  };
  const KEYS = { ArrowRight: () => at + 1, ArrowLeft: () => at - 1, PageDown: () => at + 1, PageUp: () => at - 1, Home: () => 0, End: () => cards.length - 1 };
  const turns = pager(count, ["Previous Card", () => turn(at - 1), { id: "wrapped-before" }], ["Next Card", () => turn(at + 1), { id: "wrapped-after" }]);
  const dialog = h("dialog", {
    class: "wrapped",
    "aria-labelledby": "wrapped-name",
    onkeydown: (event) => {
      if (event.ctrlKey || event.metaKey || event.altKey || !KEYS[event.key]) return;
      event.preventDefault();
      turn(KEYS[event.key]());
    },
    onclose: () => {
      resized.disconnect();
      dialog.remove();
      setAddress(null);
      if (opener && document.activeElement === document.body) document.getElementById(opener)?.focus();
    },
  },
  h("div", { class: "wrapped-head" }, h("h2", { id: "wrapped-name" }, name), iconButton("Close", "close", () => dialog.close(), { id: "wrapped-close" })),
  track,
  h("div", { class: "wrapped-foot" }, turns, button("Save Picture", "picture", () => save(cards[at], name), { id: "wrapped-save", class: "line" })),
  said);
  track.addEventListener("scroll", () => {
    if (gliding) return;
    const next = Math.round(track.scrollLeft / track.clientWidth);
    if (next !== at && cards[next]) show(next);
  }, { passive: true });
  // A finger takes over from an arrow at once.
  track.addEventListener("pointerdown", () => {
    clearTimeout(gliding);
    gliding = 0;
  });
  // Everything is drawn for the size it has, so its small text stays readable.
  const resized = new ResizeObserver(() => {
    // All sizes are read first, or the browser would lay them all out for each card.
    sizes = all.map(({ size }) => size());
    have.clear();
    track.scrollTo({ left: at * track.clientWidth, behavior: "instant" });
    paintCard(at);
    soon();
  });
  document.body.append(dialog);
  dialog.showModal();
  show(0);
  (cards.length > 1 ? document.getElementById("wrapped-after") : document.getElementById("wrapped-close")).focus();
  resized.observe(track);
}

/* ---------- The way in, on Goals ---------- */

const label = (time) => (time.length === 4 ? time : monthName(`${time}-01`));

/** The year and the month that are worth looking at now: those that go on, or in
 * their first two weeks the ones before. */
function usual(today, first) {
  const year = today.slice(0, 4);
  const lastYear = today.slice(5) < "01-15" && first < `${year}-01-01`;
  const lastMonth = today.slice(8) < "15" && first < monthStart(today);
  return [lastYear ? String(year - 1) : year, (lastMonth ? addMonths(today, -1) : today).slice(0, 7)];
}

function choose() {
  const { day: today, first_day: first } = store.today;
  const years = [], months = [];
  for (let year = Number(today.slice(0, 4)); year >= Number(first.slice(0, 4)); year--) years.push(String(year));
  for (let month = monthStart(today); month >= monthStart(first); month = addMonths(month, -1)) months.push(month.slice(0, 7));
  const own = h("div", { class: "pair", hidden: true },
    field("First day", h("input", { id: "from", type: "date", value: monthStart(today), max: today })),
    field("Last day", h("input", { id: "to", type: "date", value: today, max: today })));
  const option = (time) => h("option", { value: time }, label(time));
  const which = h("select", { id: "wrapped-time", autofocus: true, oninput: () => (own.hidden = which.value !== "days") },
    h("option", { value: "all" }, "Everything so far"), h("option", { value: "days" }, "Other days"),
    h("optgroup", { label: "Years" }, years.map(option)), h("optgroup", { label: "Months" }, months.map(option)));
  which.value = years[0];
  open({
    title: "Choose a Time",
    confirm: "Open Wrapped",
    fields: [field("Time", which), own],
    check: () => {
      if (which.value !== "days") return "";
      if (!value("from") || !value("to")) return ofDays("Both days are needed. For a single day, choose it twice.", "from", "to");
      return value("from") > value("to") ? ofDays("The first day needs to be before the last one.", "from", "to") : "";
    },
    send: async () => {
      const time = which.value === "days" ? `${value("from")}_${value("to")}` : which.value;
      const answer = await get(wrapped(time));
      // Once this dialog has closed.
      setTimeout(() => openWrapped(time, "wrapped-other", answer));
    },
  });
}

export function wrappedPanel() {
  const { day: today, first_day: first } = store.today;
  if (!first || first > today) return null;
  return h("section", { class: "panel", id: "wrapped" }, h("h2", {}, "Wrapped"),
    h("p", {}, "A month or a year on a few cards, to look back on and to share."),
    h("div", { class: "doors" }, usual(today, first).map((time, i) => {
      const door = h("button", { type: "button", class: "door", id: `wrapped-${i}`, "aria-label": `Open ${label(time)}`, onclick: pressing(() => openWrapped(time, `wrapped-${i}`)) },
        h("b", {}, i ? label(time).split(" ")[0] : time), icon("right", 24));
      wear(door, dress({ kind: i ? "characters" : "time" }));
      return door;
    })),
    h("div", { class: "ways" }, button("Choose Another Time", "history", choose, { id: "wrapped-other", class: "plain" })));
}
