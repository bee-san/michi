// Runs inside every page that bench.mjs opens, before the page's own scripts. It notes when
// something was asked for, when anything on the page changed, and when that had been drawn.
// `window.bench` is all the page can see of it.

(() => {
  if (window !== top) return;
  /** So long nothing may move before the page counts as finished. It is not in the results. */
  const QUIET = 200;
  const LONGEST = 25000;
  const fetched = window.fetch.bind(window);
  const read = Response.prototype.json;

  let run = null;
  let flying = 0;
  let active = 0;
  let scheduled = false;
  /** Frames that were asked for and aren't on the screen yet. */
  let drawing = 0;
  let latest;
  /** When the last file arrived, also one that was fetched ahead. */
  let loaded = 0;
  /** Every task over 50 ms, every frame over 50 ms with its scripts, and every shift. */
  const tasks = [], frames = [], shifts = [];
  const watch = (type, list) => {
    try {
      new PerformanceObserver((seen) => list.push(...seen.getEntries())).observe({ type, buffered: true });
    } catch {
      // This browser doesn't have it.
    }
  };
  watch("longtask", tasks);
  watch("long-animation-frame", frames);
  watch("layout-shift", shifts);
  new PerformanceObserver(() => (loaded = performance.now())).observe({ type: "resource", buffered: true });
  performance.setResourceTimingBufferSize(5000);

  /** Something changed. The moment that counts is when the frame with it has been drawn. */
  function changed(what) {
    active = performance.now();
    latest = what;
    if (scheduled) return;
    scheduled = true;
    drawing++;
    requestAnimationFrame(() => {
      scheduled = false;
      const { port1, port2 } = new MessageChannel();
      port1.onmessage = () => {
        drawing--;
        const now = performance.now();
        active = Math.max(active, now);
        if (!run || run.from === null || now < run.from) return;
        run.first ??= now;
        run.last = now;
        run.what = latest;
        if (run.drawn === undefined && run.isDrawn()) run.drawn = now;
      };
      port2.postMessage(0);
    });
  }

  /** The clock of a timer, what only a screen reader hears, and what is left of a cover's
   * glide are no answer to a press. */
  const counts = ({ type, target, attributeName }) => {
    const element = target.nodeType === 1 ? target : target.parentElement;
    if (!element || element.closest("head, #elapsed, .vh")) return false;
    if (type !== "attributes") return true;
    if (element === document.documentElement) return attributeName === "data-theme";
    return !(attributeName === "style" && element.matches("img, li")) && !attributeName.startsWith("aria-value");
  };
  const named = (element) => `${element.nodeName.toLowerCase()}${element.id ? "#…" : ""}${typeof element.className === "string" && element.className ? `.${element.className.trim().split(/\s+/)[0]}` : ""}`;
  new MutationObserver((changes) => {
    const last = changes.findLast(counts);
    if (last) changed(`${last.type} ${last.attributeName ?? ""} ${named(last.target)}`);
  }).observe(document, { subtree: true, childList: true, characterData: true, attributes: true });
  // A switch or a field shows its new state without a change in the document.
  for (const type of ["change", "input"]) addEventListener(type, () => changed(type), true);

  const inView = (element) => {
    // What is folded away has a size too.
    if (!element.checkVisibility()) return false;
    const box = element.getBoundingClientRect();
    return box.width > 0 && box.height > 0 && box.bottom > 0 && box.top < innerHeight && box.right > 0 && box.left < innerWidth;
  };
  addEventListener("load", ({ target }) => target instanceof HTMLImageElement && inView(target) && changed("a picture"), true);
  // Letters for what is folded away come a second after the page, whatever is pressed then.
  // So they only count for a page that opens.
  document.fonts.addEventListener("loadingdone", () => run?.opens && changed("a font"));
  // While a part of a day is typed, the field changes and says nothing.
  addEventListener("keydown", ({ target }) => target.type?.startsWith("date") && changed("a key"), true);

  // Both parts of a call: until the answer begins, and until it has been read.
  const during = async (work) => {
    flying++;
    try {
      return await work;
    } finally {
      flying--;
      active = performance.now();
    }
  };
  window.fetch = (...asked) => during(fetched(...asked));
  Response.prototype.json = function () {
    return during(read.call(this));
  };

  // A picture that is saved has been handed over. The file itself stays here.
  const follow = HTMLAnchorElement.prototype.click;
  HTMLAnchorElement.prototype.click = function () {
    if (!this.download) return follow.call(this);
    window.bench.saved = true;
    changed("a file");
  };

  const page = () => document.getElementById("main");
  let heading = null;
  /** Whether #main has a page in it, and not the one from before. */
  const isDrawn = () => {
    const title = page()?.querySelector("h1");
    return Boolean(title) && title !== heading && page().children.length > 1 && !(page().children.length === 2 && page().lastElementChild.textContent === "Loading…");
  };

  // The first of them is the press.
  for (const type of ["pointerdown", "pointerup", "click", "keydown", "beforeinput", "input", "change", "pointermove"]) {
    addEventListener(type, (event) => {
      if (run && run.from === null && (!run.on || run.on === type)) run.from = event.timeStamp;
    }, true);
  }

  const round = (n) => (n === undefined ? null : Math.round(n * 10) / 10);
  const plain = (address) => {
    const { pathname, search } = new URL(address, location.href);
    const path = decodeURIComponent(pathname).replace(/[0-9a-f]{16}(?![0-9a-f])|[0-9a-f]{8}-[0-9a-f-]{27}/g, "…").replace(/(\/kanji\/|\/words\/).[^/]*/u, "$1…");
    return path + search.replace(/=[^&]*/g, (value) => (/^=(day|week|month|year|all|grade|jlpt|common|range)$/.test(value) ? value : ""));
  };

  function finish() {
    const { from, first, drawn, last, what } = run;
    const between = (entry) => entry.startTime + entry.duration > from && entry.startTime < last;
    const long = tasks.filter(between);
    const slowest = frames.filter(between).toSorted((a, b) => b.duration - a.duration)[0];
    const loads = performance.getEntriesByType("resource").filter((entry) => entry.startTime >= from - 1 && entry.responseEnd <= last + 1);
    const opened = from === 0 ? performance.getEntriesByType("navigation") : [];
    const all = [...opened, ...loads];
    run = null;
    return {
      first: round(first - from), drawn: drawn === undefined ? null : round(drawn - from), done: round(last - from),
      last: what,
      longest: round(Math.max(0, ...long.map((task) => task.duration))),
      blocked: round(long.reduce((sum, task) => sum + task.duration - 50, 0)),
      shift: Math.round(shifts.filter((entry) => entry.startTime >= from).reduce((sum, entry) => sum + entry.value, 0) * 10000) / 10000,
      requests: all.filter((entry) => entry.transferSize > 0).length,
      bytes: all.reduce((sum, entry) => sum + entry.transferSize, 0),
      calls: loads.filter((entry) => entry.initiatorType === "fetch" && entry.name.includes("/api/")).map((entry) => [plain(entry.name), round(entry.startTime - from), round(entry.duration)]),
      frame: slowest && {
        long: round(slowest.duration), layout: slowest.styleAndLayoutStart ? round(slowest.startTime + slowest.duration - slowest.styleAndLayoutStart) : 0,
        scripts: slowest.scripts.toSorted((a, b) => b.duration - a.duration).slice(0, 3).map((script) => [`${script.sourceURL.split("/").at(-1)}:${script.sourceFunctionName || script.invoker}`, script.sourceCharPosition, round(script.duration)]),
      },
    };
  }

  /** Nothing is on its way, and nothing has moved for a moment. */
  const quiet = () => !flying && !drawing && performance.now() - active >= QUIET && document.fonts.status !== "loading"
    && [...document.images].every((picture) => picture.complete || !inView(picture));
  /** Waits for something, and says what it was waiting for if it never comes. */
  const wait = (test, then, why) => new Promise((good, bad) => {
    const began = performance.now();
    const look = setInterval(() => {
      try {
        if (test()) {
          clearInterval(look);
          good(then());
        } else if (performance.now() - began > LONGEST) throw Error(`not there after ${LONGEST / 1000} s: ${why()}`);
      } catch (problem) {
        clearInterval(look);
        bad(problem);
      }
    }, 20);
  });

  window.bench = {
    saved: false,
    isDrawn,
    /** Begins to watch. `from` is when it began, or null for the next press; `on` is the only
     * event that counts as the press; `done` says whether what was asked for is there. */
    arm({ from = null, on, done = () => true, fresh = false } = {}) {
      heading = fresh ? page()?.querySelector("h1") : null;
      run = { from, on, done, isDrawn, opens: fresh || from === 0 };
    },
    want: (done) => (run.done = done),
    back() {
      run.from = performance.now();
      history.back();
    },
    /** The numbers, once it is there and nothing moves any more. */
    result: () => wait(() => run.last !== undefined && quiet() && run.done(), finish,
      () => (run.from === null ? "no press arrived" : run.last === undefined ? "nothing changed" : quiet() ? "it came to rest without what was asked for" : "it never came to rest")),
    /** Before a press: the page is there, and so are the files it fetches ahead. */
    calm: (drawn) => wait(() => quiet() && performance.now() - loaded > QUIET && (!drawn || isDrawn()), () => null, () => "it never came to rest"),
  };
  // A page that opens is watched from the moment it was asked for.
  window.bench.arm({ from: 0, done: isDrawn });
})();
