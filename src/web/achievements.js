// Achievements: the last ones that were earned, the nearest ones, and all of
// them by kind.

import { asks } from "./asks.js";
import { button, call, change, dayShort, get, h, icon, num } from "./kit.js";
import { bar, huge, inJapanese, note } from "./parts.js";
import { badge } from "./badges.js";

/** How far one is that isn't earned. */
const far = ({ done, target, text }) => text && [bar(done / target, text), h("span", { class: "sub" }, text)];

/** The title that earned it. */
const by = ({ key, title, title_id, cover }) => title && h("a", { class: "earned-by", id: `by-${key}`, href: `/shelf?title=${title_id}` },
  cover && h("img", { loading: "lazy", decoding: "async", width: 32, height: 45, alt: "", src: cover.small }), h("span", inJapanese(title), title));

const stamp = (one) => h("li", { class: "stamp" }, badge(one),
  h("div", {}, h("h3", {}, one.name), one.what && h("p", {}, one.what),
    one.day ? h("p", { class: "ok" }, icon("check", 18), h("span", {}, `${one.new ? "New, " : ""}${dayShort(one.day)}`)) : far(one), by(one)));

/** The last ones, large and next to each other. */
const latestOnes = (latest) => h("ul", { class: "latest" }, latest.map((one) =>
  h("li", {}, badge(one, 112), h("h3", {}, one.name), one.what && h("p", { class: "sub" }, one.what), h("span", { class: "sub" }, dayShort(one.day)))));

/** What was earned and the next step of each kind. The steps after it are one press away,
 * or a phone would have twenty dashed stamps under each other. */
function group({ key, name, achievements }) {
  const kindOf = (one) => /:\d+$/.test(one.key) && one.key.split(":")[0];
  const later = achievements.filter((one, i) => !one.day && kindOf(one) && achievements.slice(0, i).some((other) => !other.day && kindOf(other) === kindOf(one)));
  return h("section", { class: "panel", id: `of-${key}` }, h("h2", {}, name),
    h("ul", { class: "stamps" }, achievements.filter((one) => !later.includes(one)).map(stamp)),
    later.length > 0 && h("details", { id: `later-${key}` }, h("summary", {}, `${num(later.length)} More to Earn`), h("ul", { class: "stamps" }, later.map(stamp))));
}

/** On Goals: the last ones, and the way to all of them. */
export const achievementsPanel = ({ on, earned, latest }) => on && earned > 0 && h("section", { class: "panel", id: "achievements" },
  h("h2", {}, "Achievements"), latestOnes(latest),
  h("div", { class: "ways" }, h("a", { class: "btn line", id: "all-achievements", href: "/achievements" }, "See All Achievements")));

const back = () => h("div", { class: "back" }, h("a", { class: "btn plain", href: "/goals", id: "to-goals" }, icon("left"), "Goals"));

/** They were shown, so Today has no note about them any more. */
function seen(groups) {
  const keys = groups.flatMap((group) => group.achievements).filter((one) => one.new).map((one) => one.key);
  if (keys.length && document.visibilityState === "visible") call("POST", "/achievements/seen", { keys }).catch(() => {});
}

export async function view({ reload }) {
  const { on, earned, secrets, latest, nearest, groups } = await get(asks("/achievements").achievements);
  if (!on) {
    const show = async () => {
      try {
        await change("PATCH", "/settings", { achievements: true });
        await reload();
      } catch (problem) {
        note(problem.message);
      }
    };
    return [back(), h("section", { class: "panel start" }, h("h2", {}, "Achievements Are Hidden"), h("p", {}, "What you have earned is still here."),
      button("Show Achievements", null, show, { class: "primary", id: "show-achievements" }))];
  }
  if (!groups.length) return [back(), h("section", { class: "panel start" }, h("h2", {}, "Nothing Here Yet"), h("p", {}, "Log some time, and the first ones to earn appear here."))];
  seen(groups);
  return [
    back(),
    h("section", { class: "panel", id: "latest" }, huge([[earned, "earned"]], `${num(earned)} earned`),
      secrets > 0 && h("p", { class: "say" }, secrets === 1 ? "One more is secret." : `${num(secrets)} more are secret.`),
      latest.length > 0 && [h("h2", {}, "The Latest"), latestOnes(latest)]),
    nearest.length > 0 && h("section", { class: "panel", id: "nearest" }, h("h2", {}, "Coming Up"),
      h("ul", { class: "coming" }, nearest.map((one) => h("li", {}, badge(one), h("div", {}, h("h3", {}, one.name), far(one)))))),
    groups.map(group),
  ];
}
