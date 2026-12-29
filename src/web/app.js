// The frame around the pages: which one is open, the buttons that are always
// there, and drawing a page again when something has changed.

import { about, ahead, cameAt, changed, remember } from "./asks.js";
import { Problem, button, get, h, icon, iconButton, later, now, pressing, store } from "./kit.js";
import { alphabet } from "./letters.js";
import { forgetNews, inJapanese, note } from "./parts.js";
import { addTime, startTimer, stopTimer } from "./dialogs.js";
import { emptyWall } from "./wall.js";

// The server puts the scripts of the page that is opened into index.html.
const PAGES = [
  { path: "/", name: "Today", icon: "today", script: () => import("./today.js") },
  { path: "/shelf", name: "Shelf", icon: "shelf", script: () => import("./shelf.js") },
  { path: "/goals", name: "Goals", icon: "goals", script: () => import("./goals.js") },
  // Not in the menu: it opens from Goals, which is marked there.
  { path: "/achievements", name: "Achievements", under: "/goals", script: () => import("./achievements.js") },
  { path: "/history", name: "History", icon: "history", script: () => import("./history.js") },
  { path: "/charts", name: "Charts", icon: "charts", script: () => import("./charts.js") },
  { path: "/settings", name: "Settings", icon: "settings", script: () => import("./settings.js") },
];
const main = document.getElementById("main");

/* ---------- The timer and Add Time ---------- */

const onPhone = matchMedia("(max-width: 699px)");

function elapsed() {
  const seconds = Math.max(0, Math.floor((now() - Date.parse(store.today.timer.start)) / 1000));
  const two = (n) => String(n).padStart(2, "0");
  const [hours, minutes] = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60];
  return `${hours ? `${hours}:${two(minutes)}` : minutes}:${two(seconds % 60)}`;
}

function drawActions() {
  const timer = store.today?.timer;
  const stop = async () => {
    try {
      await stopTimer(reload);
    } catch (problem) {
      note(problem.message);
      await reload();
    }
  };
  const start = () => startTimer(reload);
  const timerButton = timer
    ? h("button", { type: "button", class: "btn line running", id: "timer", "aria-label": `Stop timer: ${timer.title || timer.activity}`, onclick: pressing(stop) },
      icon("stop"), h("span", { class: "wide-only" }, "Stop Timer"), h("span", { class: "n", id: "elapsed", "aria-hidden": "true" }, elapsed()))
    : onPhone.matches ? iconButton("Start timer", "play", start, { id: "timer", class: "line" }) : button("Start Timer", "play", start, { id: "timer", class: "line" });
  redraw(document.getElementById("actions"), [
    timer && h("p", { class: "sub running-what" }, `Timer: ${timer.title || timer.activity}`),
    timerButton,
    button("Add Time", "add", () => addTime(reload), { class: "primary", id: "add" }),
  ].filter(Boolean));
}
onPhone.addEventListener("change", () => {
  if (!store.today) return;
  drawActions();
  // It folds other things there.
  for (const part of document.querySelectorAll("#more-now, #finder")) part.open = !onPhone.matches;
  if (here()?.path === "/") reload();
});

setInterval(() => {
  const place = document.getElementById("elapsed");
  if (place && store.today?.timer) place.textContent = elapsed();
}, 1000);

/* ---------- Drawing ---------- */

/** Replaces what has changed in a place. The rest stays where it is, and with
 * it the focus, a selection, and where a screen reader is reading. */
function redraw(place, nodes) {
  // Only what was pressed says that it is at work. The rest of its panel is the same.
  for (const pressed of place.querySelectorAll("[aria-busy]")) pressed.removeAttribute("aria-busy");
  const focus = place.contains(document.activeElement) ? document.activeElement.id : "";
  const unfolded = [...place.querySelectorAll("details[open][id]")].map((details) => details.id);
  nodes.forEach((node, i) => {
    const old = place.children[i];
    if (!old) place.append(node);
    else if (!old.isEqualNode(node)) old.replaceWith(node);
  });
  while (place.children.length > nodes.length) place.lastElementChild.remove();
  for (const id of unfolded) document.getElementById(id)?.setAttribute("open", "");
  if (!focus || document.activeElement?.id === focus) return;
  const again = document.getElementById(focus);
  // The last arrow of a pair has nowhere left to go: the other one has.
  (again?.disabled ? again.parentElement.querySelector("button:enabled") : again)?.focus({ preventScroll: true });
}

const wallPlace = document.getElementById("wall");
/** What was hung there last, so that a picture that stays isn't loaded again. */
let hung = "";

/** The cover next to the page of a title, and nothing next to others. */
function hang(wall) {
  const next = wall?.outerHTML ?? "";
  if (next === hung) return;
  hung = next;
  // As wide as the cover needs, so that nothing is cut off it.
  wallPlace.parentElement.style.setProperty("--shape", wall?.dataset.shape ?? "0.68");
  wallPlace.replaceChildren(...[wall].filter(Boolean));
}

const here = () => PAGES.find((entry) => entry.path === location.pathname);
const walled = () => location.pathname === "/shelf" && new URLSearchParams(location.search).has("title");

/** The titles were a part of History once. Old links lead to the shelf. */
function lead() {
  const params = new URLSearchParams(location.search);
  if (location.pathname !== "/history" || !(params.has("title") || params.get("view") === "titles")) return;
  params.delete("view");
  window.history.replaceState(window.history.state, "", `/shelf${params.size ? `?${params}` : ""}`);
}

function drawNavigation() {
  document.getElementById("pages").replaceChildren(...PAGES.filter((entry) => !entry.under).map((entry) =>
    h("a", { class: "nav", href: entry.path, "aria-current": entry === here() ? "page" : entry.path === here()?.under && "true" }, icon(entry.icon, 22), h("span", {}, entry.name))));
  // On a phone the bar has room for five pages, and Settings is up here.
  const settings = document.getElementById("to-settings");
  settings.replaceChildren(icon("settings", 22));
  settings.toggleAttribute("aria-current", false);
  if (here()?.path === "/settings") settings.setAttribute("aria-current", "page");
}

function failed(problem) {
  const stale = problem.status === 401;
  return h("section", { class: "panel problem", role: "alert" }, icon("warning", 28),
    h("div", {}, h("p", {}, problem.message),
      button(stale ? "Reload Page" : "Try Again", "reload", () => (stale ? location.reload() : show()), { class: "primary", id: "again" })));
}

/* ---------- Where they were on a page, and a cover that comes along ---------- */

const still = matchMedia("(prefers-reduced-motion: reduce)");
// The browser would do it before the page is drawn.
window.history.scrollRestoration = "manual";
/** How far each page of this visit was scrolled, by the number of its address. */
const scrolled = new Map();
let address = window.history.state?.n ?? 0;
/** Where the page that is drawn next begins, or null to leave it where it is. After
 * a reload that is where it was. */
let place = performance.getEntriesByType("navigation")[0]?.type === "navigate" ? null : Number(sessionStorage.getItem("michi-place")) || null;
addEventListener("scroll", () => place === null && scrolled.set(address, scrollY), { passive: true });
addEventListener("pagehide", () => sessionStorage.setItem("michi-place", String(scrollY)));

/** How high each title on the shelf was when they left it. Far away ones have a guessed
 * height, and with other guesses the same place would show other titles. */
const heights = new Map();
function leave() {
  const books = [...main.querySelectorAll(".shelf li")];
  if (books.length) heights.set(address, { width: innerWidth, of: new Map(books.map((one) => [one.firstElementChild.id, one.getBoundingClientRect().height - 12])) });
}

/** Goes to that place once there is something new on the page. */
function settle() {
  const were = place && heights.get(address);
  if (were && were.width === innerWidth) {
    const books = [...main.querySelectorAll(".shelf li")];
    for (const one of books) if (were.of.has(one.firstElementChild.id)) one.style.containIntrinsicSize = `auto ${were.of.get(one.firstElementChild.id)}px`;
  }
  if (place !== null) scrollTo(0, place);
  place = null;
}

/** The cover they pressed, or the one of the title they leave: `{ picture, to }`,
 * where `to` finds it on the next page. */
let carried = null;
const onWall = () => wallPlace.querySelector("img");
const visible = (picture) => {
  const box = picture?.isConnected && picture.getBoundingClientRect();
  return box && box.width > 0 && box.bottom > 0 && box.top < innerHeight;
};

/** Draws a page. If a cover is on this one and on the next, it moves there. */
async function carry(draw) {
  const { picture, to } = carried ?? {};
  carried = null;
  if (still.matches || !document.startViewTransition || !visible(picture)) return draw();
  let there;
  picture.style.viewTransitionName = "cover";
  const moving = document.startViewTransition(() => {
    picture.style.viewTransitionName = "";
    draw();
    there = to();
    // The shelf leaves out what isn't near the screen, and it was just made.
    there?.closest("li")?.style.setProperty("content-visibility", "visible");
    if (!visible(there)) return;
    there.style.viewTransitionName = "cover";
    // The small one is here already, until the sharp one is.
    there.style.backgroundImage = `url(${picture.currentSrc})`;
  });
  // Another page can cut it short, which is no mistake.
  moving.ready.catch(() => {});
  moving.finished.catch(() => {}).then(() => {
    there?.style.removeProperty("view-transition-name");
    there?.closest("li")?.style.removeProperty("content-visibility");
  });
  await moving.updateCallbackDone;
}

/** Says that the next page is on its way, over the one that is still up. */
const sayLoading = () => document.getElementById("note").replaceChildren(h("div", { class: "note waits", id: "loading" }, "Loading…"));
const loaded = () => document.getElementById("loading")?.remove();

let turn = 0;
let drawnAt = 0;
/** The note says that the server doesn't answer. */
let silent = false;

const gap = () => window.scheduler?.yield?.() ?? new Promise((go) => setTimeout(go));

/** Reads what the open page needs and draws it. `quiet` leaves the old page up
 * until then, and also if it fails. `timed` is one they didn't ask for: it takes
 * no other note away. `same` is another part of what is open, which needs only the
 * answers that aren't here. Never throws. */
async function show({ quiet = false, timed = false, same = false } = {}) {
  const mine = ++turn;
  const entry = here();
  if (!entry) {
    hang(null);
    document.title = "Not Found – Michi";
    redraw(main, [h("h1", { id: "page-name", tabindex: -1 }, "Nothing Here"), h("p", { class: "panel" }, "There is no page at this address. Choose one from the menu.")]);
    return settle();
  }
  document.title = `${entry.name} – Michi`;
  // While the next page is on its way, the old one stays. After a moment it says so.
  const waiting = () => {
    // A cover that comes along needs the page it is on, however long the next one takes.
    if (!still.matches && visible(carried?.picture)) return sayLoading();
    if (!walled()) hang(null);
    else if (!wallPlace.firstElementChild) hang(emptyWall());
    if (!walled()) window.look.wear(null);
    main.className = walled() ? "" : `page-${entry.name.toLowerCase()}`;
    redraw(main, [heading(), h("p", { class: "sub" }, "Loading…")]);
    scrollTo(0, 0);
  };
  // The first page has its width from the start, so the frame doesn't move.
  if (!main.querySelector("h1") && !walled()) main.className = `page-${entry.name.toLowerCase()}`;
  const heading = (name = entry.name) => h("h1", { id: "page-name", tabindex: -1, class: name.length > 24 && "long", ...inJapanese(name) }, name);
  const slow = quiet || setTimeout(waiting, 400);
  ahead(location.href, same);
  try {
    const [answer, { activities }, page] = await Promise.all([get("/today"), get("/activities"), later(entry.script), alphabet()]);
    if (mine !== turn) return;
    Object.assign(store, { today: answer, activities, readAt: cameAt(answer) });
    remember(answer);
    drawActions();
    /** `colours` are those of a cover, or null for Michi's own. `said` is for those who
     * hear the page: what has just changed on it. */
    const draw = ({ title, nodes, wall, colours = null }, said = "") => {
      if (title) document.title = `${title} – Michi`;
      // Only what they turned themselves fades over. A page that opens is just there.
      document.documentElement.classList.toggle("turns", said !== "");
      window.look.wear(colours);
      hang(wall);
      main.className = wall ? "" : `page-${entry.name.toLowerCase()}`;
      redraw(main, [heading(title), ...nodes.flat(9).filter(Boolean)]);
      if (said) document.getElementById("heard").textContent = said;
    };
    const context = { params: new URLSearchParams(location.search), reload, go, mark, draw };
    // A page can have a name of its own, such as that of a title.
    const drawn = await page.view(context);
    if (mine !== turn) return;
    if (!quiet) clearTimeout(slow);
    // Making a page and laying it out are two pieces of work, with a gap for a press.
    await gap();
    if (mine !== turn) return;
    await carry(() => {
      loaded();
      draw(Array.isArray(drawn) ? { nodes: drawn } : drawn);
      settle();
    });
    drawnAt = performance.now();
    if (silent) note("");
    silent = false;
  } catch (problem) {
    if (mine !== turn) return;
    loaded();
    // Anything but a refused call is a mistake in these scripts.
    if (problem.status === undefined) console.error(problem);
    if (quiet) {
      if (timed && document.getElementById("note").hasChildNodes()) return;
      silent = true;
      note(problem.message, { label: "Try Again", icon: "reload", run: reload });
    } else {
      carried = null;
      hang(null);
      window.look.wear(null);
      main.className = `page-${entry.name.toLowerCase()}`;
      redraw(main, [heading(), failed(problem)]);
      settle();
    }
  } finally {
    if (!quiet) clearTimeout(slow);
  }
}
const reload = () => show({ quiet: true });

/** Changes what comes after “?” in the address, so that a day or a range can
 * be linked to and survives a reload. `mark` does only that, for what is drawn already. */
const mark = (changes) => window.history.replaceState(window.history.state, "", changed(changes));
function go(changes) {
  mark(changes);
  return show({ quiet: true, same: true });
}

/* ---------- Moving between pages ---------- */

const titleHere = () => (walled() ? new URLSearchParams(location.search).get("title") : null);
/** The title whose page is open. An address has changed already when it is asked. */
let shownTitle = titleHere();
/** From the page of a title its cover goes back to its place on the shelf, or on Today. */
const backTo = (id, path) => (id && ["/", "/shelf"].includes(path) ? { picture: onWall(), to: () => (document.getElementById(`book-${id}`)
  ?? document.querySelector(`#now-title[href$="=${id}"]`)?.closest("#now"))?.querySelector("img") } : null);

async function arrive() {
  lead();
  shownTitle = titleHere();
  note("");
  forgetNews();
  drawNavigation();
  await show();
  main.querySelector("h1")?.focus({ preventScroll: true });
  // A link can be to one part of a page.
  if (location.hash) document.getElementById(location.hash.slice(1))?.scrollIntoView();
}

document.addEventListener("click", (event) => {
  const link = event.target.closest?.("a[href^='/']");
  if (!link || event.button || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
  event.preventDefault();
  const from = titleHere();
  const to = new URL(link.href);
  // With the keys, a page is there at once.
  if (event.detail) carried = to.searchParams.has("title") ? { picture: link.querySelector("img") ?? link.closest("#now")?.querySelector(".stands img"), to: onWall } : backTo(from, to.pathname);
  leave();
  address = Date.now();
  window.history.pushState({ n: address }, "", link.href);
  place = 0;
  arrive();
});
addEventListener("popstate", (event) => {
  leave();
  address = event.state?.n ?? 0;
  place = scrolled.get(address) ?? 0;
  // A swipe back on a phone brings a movement of its own.
  if (!event.hasUAVisualTransition) carried = backTo(shownTitle, location.pathname);
  arrive();
});

/* ---------- A link that is about to be pressed ---------- */

/** The address behind it: of a link, or of a button that shows another part of the page. */
const leadsTo = (event) => {
  const one = event.target.closest?.("a[href^='/'], [data-to]:not(:disabled)");
  return one && { one, href: new URL(one.dataset.to ?? one.href, location.href).href };
};
let resting = 0;
// A pointer that only passes by asks for nothing, and neither does one on the page it is on.
addEventListener("pointerover", (event) => {
  const link = leadsTo(event);
  clearTimeout(resting);
  if (link && event.pointerType === "mouse" && link.href !== location.href && !navigator.connection?.saveData) resting = setTimeout(() => about(link.href), 60);
});
// A finger on the menu can only mean one thing. On a cover it can also begin to scroll.
addEventListener("pointerdown", (event) => {
  const link = leadsTo(event);
  clearTimeout(resting);
  if (link && !event.button && link.href !== location.href && (event.pointerType === "mouse" || link.one.matches("header a, [data-to]:not(.day)"))) about(link.href);
});

/* ---------- Staying up to date ---------- */

const busy = () => document.visibilityState !== "visible" || document.querySelector("dialog[open]") || main.querySelector("[data-dragging], #days:hover");
setInterval(() => {
  if (!busy() && here()?.path === "/") show({ quiet: true, timed: true });
}, 60000);
document.addEventListener("visibilitychange", () => {
  if (!busy() && performance.now() - drawnAt > 60000) show({ quiet: true, timed: true });
});

lead();
drawNavigation();
show().then(() => {
  // The other pages, once this one is there, so that they open without a wait.
  const rest = () => PAGES.forEach(({ script }) => script().catch(() => {}));
  if (!navigator.connection?.saveData) window.requestIdleCallback ? requestIdleCallback(rest, { timeout: 4000 }) : setTimeout(rest, 1500);
});
