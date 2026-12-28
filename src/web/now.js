// The title they are on: its cover, its name, how far they are and its numbers, and
// behind one press on a phone the description and who it is from.

import { button, clock, count, dayLong, dayShort, h, icon, length, num, store } from "./kit.js";
import { bar, inJapanese, pager } from "./parts.js";
import { chooseCover, cover, creditText, description, kinds, otherNames } from "./covers.js";

/** The title they turned to, as long as the same one is the latest. */
let turned = { to: null, from: null };

export function titleOn(titles) {
  const at = turned.from === titles[0]?.id ? titles.findIndex((title) => title.id === turned.to) : 0;
  return titles[Math.max(0, at)];
}

const DID = { visual_novels: "Last Read", reading: "Last Read", watching: "Last Watched", listening: "Last Heard" };

/** What is known about when it was. */
function when({ session: { start, end, day, seconds }, activity_id }) {
  if (end === null) return ["On Now", `since ${clock(start)}`];
  if (day === store.today.day) return [DID[store.activity(activity_id)?.builtin] ?? "Last On", `today until ${clock(end)}, for ${length(seconds)}`];
  return ["Where You Left Off", dayLong(day)];
}

/** A guess has no minutes: whole hours from three on, else five minutes. The
 * server's sentence rounds in the same way. */
const roughly = (seconds) => {
  const step = seconds >= 3 * 3600 ? 3600 : 300;
  return length(Math.max(300, Math.round(seconds / step) * step));
};

/** How far they are, without a date for the end: it would move away with every
 * day off. */
function progress({ left, length: characters }) {
  if (!left) return null;
  const rest = left.seconds === null ? `${num(left.characters)} characters to go` : left.seconds > 0 ? `about ${roughly(left.seconds)} to go` : "all of it read";
  return h("div", { class: "far" }, h("p", { class: "percent" }, `${left.percent}%`),
    h("div", {}, bar(left.percent / 100, `${left.percent}% of ${num(characters)} characters read`),
      h("p", { class: "sub" }, h("span", {}, `of ${num(characters)} characters`), h("span", {}, rest))));
}

/** All of it next to its last session: in all, and below it the last session. */
function stats(title) {
  const { session } = title;
  const all = title.sessions > 1;
  const which = session.end === null || session.day === store.today.day ? "this session" : "last session";
  const cell = (name, whole, one) => (whole || one) && h("div", {}, h("dt", {}, name), h("dd", {}, (all && whole) || one || "–"), all && one && h("dd", { class: "sub" }, `${one} ${which}`));
  const some = (n) => n > 0 && num(n);
  return h("dl", { class: "in-all" },
    cell("Time", length(title.seconds), length(session.seconds)),
    cell("Characters", some(title.characters), some(session.characters)),
    cell("Characters an hour", some(title.speed), some(session.speed)),
    cell("Cards mined", some(title.cards_mined), some(session.cards_mined)),
    all && h("div", {}, h("dt", {}, "Sessions"), h("dd", {}, num(title.sessions)), h("dd", { class: "sub" }, `on ${count(title.days, "day", "days")} since ${dayShort(title.first_day)}`)),
    h("div", {}, h("dt", {}, all ? "Last session" : "Session"), h("dd", {}, `${clock(session.start)} – ${session.end === null ? "now" : clock(session.end)}`)));
}

export function titleNow(titles, { turn, reload }) {
  const title = titleOn(titles);
  if (!title) return null;
  const at = titles.indexOf(title);
  const step = (by) => () => {
    const next = titles[(at + by + titles.length) % titles.length];
    turned = { to: next.id, from: titles[0].id };
    // It comes from the side of the arrow.
    document.documentElement.classList.toggle("back", by < 0);
    turn(`${next.title}, title ${titles.indexOf(next) + 1} of ${titles.length}`);
  };
  const { facts: known, suggestions } = title;
  const [head, moment] = when(title);
  const names = otherNames(title);
  const links = (known?.links ?? []).slice(0, 5);
  return h("section", { class: `on-title panel ${title.cover ? "" : "bare"}`, id: "now", "aria-labelledby": "now-title" },
    title.cover && h("div", { class: "stands" }, cover(title, "large", { alt: `Cover of ${title.title}` })),
    h("div", { class: "now" },
      h("div", { class: "mhead" }, h("p", {}, h("b", {}, head), ` ${moment}`),
        titles.length > 1 && pager(`Title ${at + 1} of ${titles.length}`, ["Previous title", step(-1), { id: "title-before" }], ["Next title", step(1), { id: "title-after" }])),
      h("h2", { class: title.title.length > 24 ? "long" : "" }, h("a", { href: `/shelf?title=${title.id}`, id: "now-title", ...inJapanese(title.title) }, title.title)),
      names,
      h("p", { class: "sub" }, kinds(title)),
      known?.genres.length > 0 && h("p", { class: "sub theirs genres" }, known.genres.slice(0, 5).join(", ")),
      progress(title),
      !known && suggestions > 0 && h("div", { class: "find" },
        h("p", { class: "sub" }, suggestions === 1 ? "One title was found that could be this one." : `${num(suggestions)} titles were found that could be this one.`),
        button("Choose Cover", "picture", () => chooseCover(title, reload), { id: "choose-cover" })),
      stats(title),
      // Always open on a PC, where app.css leaves the summary out.
      known && h("details", { id: "more-now", open: !matchMedia("(max-width: 699px)").matches },
        h("summary", { id: "more-now-head" }, "Description and Sources"),
        known.description && description(title, 160),
        links.length > 0 && h("ul", { class: "links theirs", "aria-label": "Links" }, links.map(({ name, url }, i) =>
          h("li", {}, h("a", { class: "out", id: `link-${i}`, href: url, target: "_blank", rel: "noreferrer" }, name)))),
        creditText(title))));
}
