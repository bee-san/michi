// The parts of Goals that look ahead: goals with an end, where this is heading,
// and rest days. The server writes the sentences, as everywhere.

import { addDays, addMonths, button, change as save, count, dayShort, get, h, icon, iconButton, length, minutes, monthEnd, num, partsOf, span, store } from "./kit.js";
import { bar, done, finder, forgetNews, inJapanese, mid, note, thumb, typeOf } from "./parts.js";
import { activitySelect, changeTitle, field, jitenFor, number, ofDays, onJiten, open, value, whole } from "./dialogs.js";

/** `most` is what the server takes, in the unit of the field. */
const KINDS = {
  title: { name: "Finish a title" },
  minutes: { name: "Time", label: "Hours", most: 100000, usual: 100 },
  characters: { name: "Characters", label: "Characters", most: 1000000000, usual: 1000000 },
  cards: { name: "Cards", label: "Cards", most: 10000000, usual: 10000 },
  known_words: { name: "Known words", label: "Known words", most: 1000000, usual: 2000 },
};
const UNITS = { characters: ["character", "characters"], cards: ["card", "cards"], words: ["word", "words"], episodes: ["episode", "episodes"] };
const countsFrom = (kind) => kind === "minutes" || kind === "characters" || kind === "cards";

/** What it is, without the day. */
const what = (plan) => (plan.kind === "title" ? plan.title ?? "A title" : KINDS[plan.kind].name + (plan.activity ? `: ${plan.activity}` : ""));
/** “6,200”, and with its unit “6,200 characters”. Time always has one. */
const amount = (plan, n) => (plan.unit === "minutes" ? minutes(n) : num(n));
const withUnit = (plan, n) => (plan.unit === "minutes" ? minutes(n) : count(n, ...UNITS[plan.unit]));
/** What tells two titles of one name apart, and the day. */
const about = (plan) => `${plan.title_activity_id ? `${typeOf({ type: plan.title_type, activity: store.activity(plan.title_activity_id)?.name })}, ` : ""}by ${dayShort(plan.to)}`;
/** One that is over stays in its place for two weeks, and is then an earlier goal. */
export const isEarlier = (plan) => {
  const over = plan.state === "reached" ? plan.reached_on : plan.state === "ended" ? plan.to : null;
  return Boolean(over) && over < addDays(store.today.day, -14);
};
export const earlierPlan = (plan) => h("li", {},
  h("span", {}, what(plan), h("span", { class: "sub" }, plan.text)),
  h("b", {}, amount(plan, plan.target || plan.done)));

/* ---------- Goals with an end ---------- */

/** The sign or the cover, the name, and what and when below it. */
function heading(plan, tag = "h3") {
  const title = plan.kind === "title";
  return h(tag, { class: "plan-name" },
    title ? thumb({ cover: plan.cover, activity_id: plan.title_activity_id }) : tag !== "h3" && h("span", { class: "thumb bare" }, icon("goals", 24)),
    plan.started ? h("a", { href: `/shelf?title=${plan.title_id}`, ...inJapanese(plan.title) }, plan.title) : h("span", title ? inJapanese(what(plan)) : {}, what(plan)),
    h("span", { class: "sub" }, about(plan)));
}

/** Says that a title is finished, on the last day it had. */
async function finish(plan, reload) {
  const title = { id: plan.title_id, ...plan.of_title };
  try {
    await changeTitle(title, { status: "finished", day: "last" });
    await reload();
    note(`Marked “${plan.title}” as finished.`, { label: "Undo", run: async () => {
      await changeTitle(title, title.status ? { status: title.status, day: title.status_day } : { status: null });
      forgetNews();
      await reload();
    } });
  } catch (problem) {
    note(problem.message);
  }
}
const finishButton = (plan, reload, props) => button("Mark as Finished", "check", () => finish(plan, reload), { "aria-label": `Mark as finished: ${plan.title}`, ...props });

function one(plan, reload, plans) {
  const name = `${what(plan)} by ${dayShort(plan.to)}`;
  const of = plan.target && `of ${withUnit(plan, plan.target)}`;
  const { today } = plan;
  const over = plan.state === "ended";
  return h("li", { class: "goal" },
    heading(plan),
    mid(plan.unit === "minutes" ? partsOf(plan.done * 60).slice(0, plan.done >= 6000 ? 1 : 2) : [[plan.done]], h("span", {}, of || `${UNITS[plan.unit]?.[1] ?? ""} so far`)),
    // Finished is finished, also if the length was only a guess.
    plan.target && !(plan.kind === "title" && plan.state === "reached") && bar(plan.done / plan.target, `${amount(plan, plan.done)} ${of}`),
    plan.state === "reached" ? done(plan.text) : h("p", {}, plan.text),
    today && (today.left === 0 ? done("Today’s part is done.")
      : today.done > 0 && h("p", {}, `Today has ${amount(plan, today.done)}. ${amount(plan, today.left)} to go.`)),
    plan.heading && h("p", { class: "sub" }, plan.heading.text),
    h("div", { class: "acts" },
      plan.kind === "title" && plan.started && plan.state !== "reached" && finishButton(plan, reload, { class: "plain", id: `finish-${plan.id}` }),
      button(over ? "Choose New Date" : "Edit", over ? "history" : "pencil", () => edit(plan, reload, plans), { "aria-label": `${over ? "Choose new date" : "Edit goal"}: ${name}`, id: `plan-${plan.id}`, class: "plain" })));
}

/** What the goals with an end ask for today, on Today. */
export function partsOfToday(plans, reload) {
  const line = (plan) => {
    const { state, today, left } = plan;
    if (state === "reached") return done(plan.text);
    if (left === 0 && plan.kind === "title") return [h("p", {}, plan.text), finishButton(plan, reload, { class: "line", id: `finish-${plan.id}` })];
    const said = today.done ? `${amount(plan, today.done)} of ${withUnit(plan, plan.a_day)}` : withUnit(plan, plan.a_day);
    return [bar(today.done / plan.a_day, `${what(plan)}: ${amount(plan, today.done)} of ${withUnit(plan, plan.a_day)} today`),
      today.left === 0 ? done(said) : h("p", {}, h("b", {}, said))];
  };
  return plans.length > 0 && h("section", { class: "asked", id: "asked" }, h("h2", {}, "Goals for Today"),
    h("ul", {}, plans.map((plan) => h("li", {}, heading(plan, "div"), line(plan)))));
}

export function plansPanel(plans, reload) {
  const shown = plans.filter((plan) => !isEarlier(plan));
  return h("section", { class: "panel", id: "plans" }, h("h2", {}, "Goals With an End"),
    shown.length ? h("ul", { class: "goals" }, shown.map((plan) => one(plan, reload, plans)))
      : h("p", { class: "about-plans" }, "Something to finish by a day, such as a novel, a show, or a number of hours. What it needs each day is on Today."),
    h("div", { class: "ways" }, button("Add Goal With an End", "add", () => add(reload, { plans }), { id: "add-plan" })));
}

const dateField = (id, label, props, hint) => field(label, h("input", { id, type: "date", ...props }), hint);

/** What is wrong with the days, or nothing. */
function checkDays() {
  const [from, to] = [document.getElementById("from"), document.getElementById("to")];
  if (!to.value) return ofDays("The last day is missing. Choose one.", "to");
  if (to.value < store.today.day) return ofDays("The last day needs to be today or a later one.", "to");
  if (from && !from.value) return ofDays("The first day is missing. Choose one.", "from");
  return from && from.value > to.value ? ofDays("The first day needs to be before the last one.", "from", "to") : "";
}

const target = (kind) => whole(value("target"), 1, KINDS[kind].most);
const checkTarget = (kind) => (target(kind) === null ? `${KINDS[kind].label} need to be a whole number from 1 to ${num(KINDS[kind].most)}.` : "");
/** Time is in minutes for the server, and in hours for them. */
const inUnit = (kind) => target(kind) * (kind === "minutes" ? 60 : 1);
const FROM_HINT = "What came before it doesn’t count. For this year, choose 1 January.";

/* ---------- The title, and how long it is ---------- */

/** What the length of a title can be in. `most` is what the server takes. */
const LENGTHS = {
  characters: { name: "Characters", most: 100000000, such: "850,000" },
  episodes: { name: "Episodes", most: 10000, such: "24" },
  minutes: { name: "Hours", most: 100000, such: "40" },
};

/** Those that make sense for a title, the usual one first. */
function lengthsFor(title) {
  const activity = store.activity(title.activity_id);
  if (activity?.builtin === "watching") return ["episodes", "minutes"];
  // Games have no built-in key. Time that came without characters stays without.
  const reads = ["visual_novels", "reading"].includes(activity?.builtin);
  if (!reads && activity?.name !== "Games") return ["minutes"];
  return title.length || (reads && (title.characters > 0 || !title.seconds)) ? ["characters", "minutes"] : ["minutes", "characters"];
}

/** How long the whole of it is, in the unit they choose. `now` is what a goal has. */
function lengthFields(title, now) {
  const units = lengthsFor(title);
  if (now && !units.includes(now.unit)) units.push(now.unit);
  const place = h("div", { class: "target" });
  const select = h("select", { id: "length-unit", oninput: () => change() }, units.map((unit) => h("option", { value: unit, selected: unit === now?.unit }, LENGTHS[unit].name)));
  const change = () => {
    const unit = select.value;
    const known = now?.unit === unit ? now.length : unit === "characters" ? title.length : null;
    const soFar = { characters: title.characters > 0 && num(title.characters), minutes: title.seconds > 0 && length(title.seconds) }[unit];
    place.replaceChildren(field(`${LENGTHS[unit].name} in all`,
      number("length", known && unit === "minutes" ? Math.round(known / 60) : known, { placeholder: LENGTHS[unit].such }), soFar && `With the ${soFar} so far.`),
    ...(unit === "characters" && !known ? [onJiten(title.title)] : []));
  };
  change();
  return h("div", { class: "target" }, units.length > 1 && field("Length in", select), place);
}
const unitNow = () => document.getElementById("length-unit")?.value ?? "minutes";
const lengthNow = (unit) => whole(value("length"), 1, LENGTHS[unit].most);
function checkLength() {
  const unit = unitNow();
  if (lengthNow(unit) !== null) return "";
  const { name, most, such } = LENGTHS[unit];
  return value("length") ? `${name} need to be a whole number from 1 to ${num(most)}.` : `How long is it? Type the ${name.toLowerCase()} in all, such as ${such}.`;
}
/** The unit and the length for the server. */
const lengthSent = () => {
  const unit = unitNow();
  return { unit, length: lengthNow(unit) * (unit === "minutes" ? 60 : 1) };
};

/** Also those of which there are only cards: they can want to watch them. */
const allTitles = async () => {
  const { titles, only_cards } = await get("/titles");
  return [...titles, ...only_cards];
};

/** Finds a title by its name: one of the log, or with `fresh` also one to come.
 * `chosen` is called with it, or with nothing. The titles come once it is open. */
function picker({ all, plans, fresh, chosen }) {
  let titles, find;
  const goalOf = (title) => plans.find((plan) => plan.title_id === title.id && plan.to >= store.today.day);
  const why = (title) => (title.status === "finished" || title.status === "dropped" ? `${title.status === "finished" ? "Finished" : "Dropped"} ${dayShort(title.status_day)}`
    : goalOf(title) ? `Has a goal by ${dayShort(goalOf(title).to)}` : "");
  const list = h("div", { class: "finds", role: "radiogroup", "aria-label": "Titles" });
  const kind = h("select", { id: "new-activity", oninput: () => pick("new") }, store.activities.filter((activity) => !activity.archived && activity.builtin !== "anki")
    .map((activity) => h("option", { value: activity.id, selected: activity.builtin === "visual_novels" }, activity.name)));
  const kindField = field("What it is", kind);
  const search = h("input", { id: "plan-title", type: "search", autocomplete: "off", maxlength: 300, placeholder: "Search", oninput: () => draw() });
  let id = null;
  const typed = () => search.value.trim();
  const pick = (next) => {
    id = next;
    kindField.hidden = id !== "new";
    chosen(id === "new" ? { title: typed(), activity_id: kind.value, fresh: true } : titles.find((title) => title.id === id));
  };
  const option = (value, disabled, ...inside) => h("label", { class: "option" },
    h("input", { type: "radio", name: "picked", value, id: `pick-${value}`, checked: value === id, disabled, oninput: () => pick(value) }), inside);
  /** Each is made once, and a longer name takes it from here. */
  const made = new Map();
  const row = (title) => {
    if (!made.has(title)) made.set(title, make(title));
    made.get(title).querySelector("input").checked = title.id === id;
    return made.get(title);
  };
  const make = (title) => option(title.id, Boolean(why(title)), thumb(title),
    h("span", {}, h("b", inJapanese(title.title), title.title), h("span", { class: "sub" }, `${typeOf(title)}, ${length(title.seconds)}`),
      h("span", { class: "sub" }, why(title) || `Last on ${dayShort(title.last_day)}`)));
  function draw() {
    // Whether a name is a new one shows only once all are here.
    if (!titles) return;
    const found = find(typed());
    // What can't be chosen comes last, and says why.
    const shown = [...found.filter((title) => !why(title)), ...found.filter(why)].slice(0, 30);
    const can = shown.some((title) => !why(title));
    const before = id;
    if (id !== "new" && !shown.some((title) => title.id === id)) id = null;
    if (fresh && typed() && (!can || id === "new")) id = "new";
    if (!typed() && id === "new") id = null;
    list.replaceChildren(...shown.map(row), ...(fresh && typed() ? [option("new", false, h("span", { class: "thumb bare" }, icon("add", 24)),
      h("span", {}, h("b", inJapanese(typed()), typed()), h("span", { class: "sub" }, "Not started yet")))] : []));
    if (!list.children.length) list.append(h("p", { class: "sub" }, fresh ? "Type the name of what you want to finish." : "No title fits. Search for a part of its name."));
    kindField.hidden = id !== "new";
    // A longer name is still the same choice: what was typed below it stays.
    if (id !== before || id === "new") pick(id);
  }
  kindField.hidden = true;
  list.classList.add("waits");
  list.append(h("p", { class: "sub" }, "Loading…"));
  const here = (some) => {
    titles = some;
    find = finder(titles.filter((title) => !title.general));
    list.classList.remove("waits");
    draw();
  };
  all.then(here, (problem) => list.replaceChildren(h("p", { class: "sub", role: "alert" }, problem.message)));
  return [field("Title", search), list, fresh && kindField];
}

/** `title` is the one it is about, on its own page, and `plans` are those there are. */
export function add(reload, { title, plans }) {
  const today = store.today.day;
  if (title?.plan) return edit(title.plan, reload);
  const all = title ? null : allTitles();
  // Whoever looks for a title hears of it. Other goals need none.
  all?.catch(() => {});
  let wanted = title;
  // At “input” and not at “change”: the form checks its fields right after it, and needs the new ones.
  const kinds = h("select", { id: "plan-kind", autofocus: true, oninput: () => change() }, Object.entries(KINDS).map(([kind, { name }]) => h("option", { value: kind }, name)));
  const own = h("div", { class: "target" });
  const change = () => {
    const kind = kinds.value;
    if (kind === "title") {
      const place = h("div", { class: "target" });
      wanted = null;
      return own.replaceChildren(...picker({ all, plans, fresh: true, chosen: (next) => {
        // The kind decides what its length can be in, and its name nothing.
        const same = next?.fresh && wanted?.fresh && next.activity_id === wanted.activity_id;
        wanted = next;
        if (same) jitenFor(next.title);
        else place.replaceChildren(...(next ? [lengthFields(next)] : []));
      } }), place);
    }
    own.replaceChildren(...[
      kind === "minutes" && field("For", activityOrAll()),
      field(KINDS[kind].label, number("target", KINDS[kind].usual), kind === "known_words" && "Words on your cards in Anki that you know."),
      countsFrom(kind) && dateField("from", "First day", { value: today }, FROM_HINT),
    ].filter(Boolean));
  };
  if (!title) change();
  const checkTitle = () => (wanted ? checkLength() : "Choose a title first, or type the name of a new one.");
  open({
    title: title ? "Set Finish Date" : "Add Goal With an End",
    confirm: title ? "Set Finish Date" : "Add Goal",
    fields: [title ? [h("p", { class: "lead", ...inJapanese(title.title) }, title.title), lengthFields(title)] : [field("Goal", kinds), own],
      dateField("to", title ? "Finish by" : "Last day", { min: today, value: monthEnd(addMonths(today, 2)) })],
    check: () => (title || kinds.value === "title" ? checkTitle() : checkTarget(kinds.value)) || checkDays(),
    send: async () => {
      const kind = title ? "title" : kinds.value;
      const day = value("to");
      await save("POST", "/plans", {
        kind,
        to: value("to"),
        ...(countsFrom(kind) && { from: value("from") }),
        ...(kind === "title" ? { ...(wanted.fresh ? { title: wanted.title, activity: wanted.activity_id } : { title_id: wanted.id }), ...changedLength(wanted) } : { target: inUnit(kind) }),
        ...(kind === "minutes" && value("activity") && { activity: value("activity") }),
      });
      await reload();
      if (title) note(`Added a goal: finish “${title.title}” by ${dayShort(day)}. It is on Today and Goals.`);
    },
  });
}

/** Without the length, if it is the one a title has anyway: a number from a
 * site stays that site's. */
function changedLength(title) {
  const sent = lengthSent();
  return sent.unit === "characters" && sent.length === title.length ? { unit: sent.unit } : sent;
}

function activityOrAll() {
  const select = activitySelect("");
  select.prepend(h("option", { value: "" }, "All Japanese"));
  select.value = "";
  return select;
}

/** The same goal once more, for Undo. */
const again = (plan) => ({
  kind: plan.kind, to: plan.to,
  ...(countsFrom(plan.kind) && { from: plan.from }),
  ...(plan.kind !== "title" ? { target: plan.target } : {
    ...(plan.started ? { title_id: plan.title_id } : { title: plan.title, activity: plan.title_activity_id }),
    unit: plan.unit,
    ...(plan.unit !== "characters" && plan.target && { length: plan.target }),
  }),
  ...(plan.activity_id && { activity: plan.activity_id }),
});

function edit(plan, reload, plans) {
  const { kind } = plan;
  const today = store.today.day;
  // Hours for minutes: a target that isn't whole hours stays unless they type another.
  const before = kind === "minutes" ? Math.round(plan.target / 60) : plan.target;
  const isTitle = kind === "title";
  const title = isTitle && { title: plan.title, activity_id: plan.title_activity_id, ...plan.of_title };
  let other;
  const elsewhere = isTitle && !plan.started && store.today.first_day && h("details", { id: "elsewhere" }, h("summary", {}, "Started Under Another Name"),
    picker({ all: allTitles(), plans, chosen: (next) => (other = next) }));
  open({
    title: "Edit Goal",
    confirm: "Save Goal",
    fields: [
      h("p", { class: "lead", ...inJapanese(what(plan)) }, what(plan)),
      isTitle ? lengthFields(title, { unit: plan.unit, length: plan.target }) : field(KINDS[kind].label, number("target", before, { autofocus: true })),
      countsFrom(kind) && dateField("from", "First day", { value: plan.from }, FROM_HINT),
      dateField("to", "Last day", { value: plan.to < today ? monthEnd(addMonths(today, 1)) : plan.to, min: today, autofocus: isTitle }),
      elsewhere,
    ],
    extra: (run) => button("Delete", "trash", () => run(async () => {
      await save("DELETE", `/plans/${plan.id}`);
      await reload();
      return () => note(`Deleted the goal “${what(plan)}”.`, plan.to >= today && {
        label: "Undo",
        run: async () => {
          await save("POST", "/plans", again(plan));
          await reload();
        },
      });
    }), { class: "bad push" }),
    check: () => (isTitle ? checkLength() : checkTarget(kind)) || checkDays(),
    send: async () => {
      const changes = {};
      if (isTitle) {
        const sent = lengthSent();
        // The same for whole hours here.
        const same = sent.unit === plan.unit && (sent.unit === "minutes" ? Math.round(plan.target / 60) * 60 : plan.target) === sent.length;
        if (!same) Object.assign(changes, sent);
        if (other) changes.title_id = other.id;
      } else if (target(kind) !== before) changes.target = inUnit(kind);
      if (countsFrom(kind) && value("from") !== plan.from) changes.from = value("from");
      if (value("to") !== plan.to) changes.to = value("to");
      if (!Object.keys(changes).length) return;
      await save("PATCH", `/plans/${plan.id}`, changes);
      await reload();
    },
  });
}

/* ---------- Where this is heading ---------- */

/** Nothing at all without a pace: the server sends none from too little. */
export const headingPanel = (heading) => heading.length > 0 && h("section", { class: "panel", id: "heading" }, h("h2", {}, "Where This Is Heading"),
  h("p", {}, "A guess, if you go on as in the last 30 days."),
  h("ul", { class: "plain-list" }, heading.map((next) => h("li", {},
    h("span", {}, h("b", {}, next.name), h("span", { class: "sub" }, next.a_day_text)),
    h("span", { class: "when-about" }, next.when)))));

/* ---------- Rest days ---------- */

const restCall = (rest, on) => save("PUT", "/rest-days", { from: rest.from, to: rest.to, ...(on ? { note: rest.note } : { rest: false }) });
/** Older ones are behind one press. */
const FEW = 4;

export function restPanel(rests, reload) {
  const line = (rest) => {
    const days = span(rest.from, rest.to);
    return h("li", {}, h("span", {}, h("b", {}, days), h("span", { class: "sub" }, [rest.note, rest.days > 1 && count(rest.days, "day", "days")].filter(Boolean).join(", "))),
      iconButton(`Remove rest days: ${days}`, "trash", async () => {
        try {
          await restCall(rest, false);
          await reload();
          note(`Removed ${days} from the rest days.`, { label: "Undo", run: async () => {
            await restCall(rest, true);
            await reload();
          } });
        } catch (problem) {
          note(problem.message);
        }
      }, { class: "quiet", id: `rest-${rest.from}` }));
  };
  return h("section", { class: "panel", id: "rest" }, h("h2", {}, "Rest Days"),
    h("p", {}, "A rest day doesn’t end the streak. What you do on one still counts."),
    rests.length > 0 && h("ul", { class: "plain-list" }, rests.slice(0, FEW).map(line)),
    rests.length > FEW && h("details", { id: "more-rest" }, h("summary", {}, "Earlier Rest Days"), h("ul", { class: "plain-list" }, rests.slice(FEW).map(line))),
    h("div", { class: "ways" }, button("Add Rest Days", "add", () => addRest(reload), { id: "add-rest" })));
}

function addRest(reload) {
  const today = store.today.day;
  let chosen = "";
  const last = h("input", { id: "to", type: "date", value: today, oninput: () => (chosen = last.value) });
  const first = h("input", { id: "from", type: "date", value: today, autofocus: true, oninput: () => {
    // One day is the usual case, so the last day follows the first. What they chose
    // comes back once the first is typed to its end.
    last.value = chosen > first.value ? chosen : first.value;
  } });
  open({
    title: "Add Rest Days",
    confirm: "Add Rest Days",
    fields: [
      h("div", { class: "pair" }, field("First day", first), field("Last day", last)),
      field("What for (optional)", h("input", { id: "rest-note", maxlength: 60, autocomplete: "off", placeholder: "Visiting family" })),
    ],
    check: () => {
      const said = (text) => ofDays(text, "from", "to");
      if (!first.value || !last.value) return said("Both days are needed. For a single day, choose it twice.");
      if (last.value < first.value) return said("The first day needs to be before the last one.");
      return addDays(first.value, 365) < last.value ? said("At most 366 days fit in here. Choose an earlier last day.") : "";
    },
    send: async () => {
      await restCall({ from: first.value, to: last.value, note: value("rest-note") }, true);
      await reload();
    },
  });
}
