// Everything that needs typing happens in a dialog: time, the timer, goals and
// activities. Each one checks while they type, and says what to change.

import { button, call, change as save, count, dayShort, get, h, icon, iconButton, length, memory, now, num, store } from "./kit.js";
import { forgetNews, note, removeEntry } from "./parts.js";

/* ---------- The frame ---------- */

/** What is wrong with days, or nothing. It is said once those fields are complete or they leave them. */
export const ofDays = (text, ...days) => text && { text, days };
const isDay = (field) => ["date", "datetime-local"].includes(field?.type);
/** While a year is typed it is 2, 20 and 202 first, and a part that is missing gives nothing. */
const unfinished = (field) => Number(field.value.slice(0, 4)) < 1000;

/** Opens a dialog. `check` gives what is wrong now, or nothing. `send` does
 * the work; if the server refuses, its sentence is shown and nothing is lost.
 * If it gives false, the dialog stays. `extra(run)` makes one more button, for which `run`
 * does another piece of work in the same way. What that gives back is done once the
 * dialog has closed. */
export function open({ title, fields, confirm, cancel = "Cancel", danger, wide, check = () => "", send, extra }) {
  const before = document.activeElement?.id;
  const error = h("p", { class: "err", id: "dialog-error", role: "alert" });
  const ok = h("button", { type: "submit", class: `btn ${danger ? "danger" : "primary"}`, id: "dialog-ok" }, confirm);
  let ready = true;
  /** Set while it is being saved. Whatever they press or type then, it isn't sent twice. */
  let sending = false;
  const say = (message) => {
    // Written only if it changed, or a screen reader says it at each key.
    if (error.textContent !== message) error.textContent = message;
    ok.disabled = sending || Boolean(message) || !ready;
  };
  const wrong = () => {
    const found = check();
    return found?.text ? found : { text: found, days: [] };
  };
  /** The days they have left since they last typed in them. */
  const left = new Set();
  let pause;
  const look = () => {
    clearTimeout(pause);
    const { text, days } = wrong();
    const typing = days.map((id) => document.getElementById(id)).filter((field) => field && !left.has(field));
    if (typing.some(unfinished)) return say("");
    // 3 is a day, and may become 31.
    if (typing.includes(document.activeElement) && error.textContent !== text) {
      say("");
      pause = setTimeout(() => say(text), 700);
    } else say(text);
  };
  const run = async (work) => {
    if (sending) return;
    clearTimeout(pause);
    sending = ok.disabled = true;
    let problem;
    try {
      const then = await work();
      if (then !== false) {
        dialog.close();
        if (typeof then === "function") then();
        return;
      }
    } catch (mistake) {
      problem = mistake;
    }
    sending = false;
    // They have closed it, and it wasn't saved after all.
    if (problem && !dialog.isConnected) return note(problem.message);
    say(problem?.message ?? "");
    // It may work the next time, unlike a value that is wrong.
    ok.disabled = false;
  };
  const form = h("form", {
    method: "dialog",
    novalidate: true,
    oninput: (event) => {
      left.delete(event.target);
      look();
    },
    onsubmit: async (event) => {
      event.preventDefault();
      if (sending) return;
      clearTimeout(pause);
      say(wrong().text);
      if (!ok.disabled) await run(send);
    },
  },
  h("h2", { id: "dialog-title" }, title), fields, error,
  h("div", { class: "row" }, extra?.(run), h("div", { class: "ends" }, h("button", { type: "button", class: "btn", onclick: () => dialog.close() }, cancel), ok)));
  form.addEventListener("focusout", ({ target, relatedTarget }) => {
    if (!isDay(target)) return;
    left.add(target);
    // A sentence that comes under a button moves it away from the press.
    if (!relatedTarget?.closest("button")) look();
  });
  const dialog = h("dialog", {
    class: wide && "wide",
    "aria-labelledby": "dialog-title",
    onclose: () => {
      clearTimeout(pause);
      dialog.remove();
      // The page may have been drawn again, and its buttons with it.
      if (before && document.activeElement === document.body) document.getElementById(before)?.focus();
    },
  }, form);
  document.body.append(dialog);
  dialog.showModal();
  dialog.querySelector("[autofocus]")?.focus();
  return {
    say,
    close: () => dialog.close(),
    /** Says on the button what it does now, and whether it can be pressed. */
    offer: (label, on) => {
      ok.textContent = label;
      ready = on;
      look();
    },
    /** While something else in it is at work, nothing can be pressed twice. */
    busy: (on) => {
      if (on) say("");
      for (const control of dialog.querySelectorAll("button")) if (control.id !== "dialog-ok") control.disabled = on;
      ok.disabled = on || Boolean(error.textContent && check());
    },
  };
}

/** Shows something in a dialog, with nothing to fill in. */
export function look({ title, content, wide }) {
  const before = document.activeElement?.id;
  const dialog = h("dialog", {
    class: `looks ${wide ? "wide" : ""}`,
    "aria-labelledby": "dialog-title",
    onclose: () => {
      dialog.remove();
      if (before && document.activeElement === document.body) document.getElementById(before)?.focus();
    },
    // A press next to it closes it, since nothing in it can be lost. So does a
    // link to another page.
    onclick: (event) => (event.target === dialog || event.target.closest("a[href^='/']")) && dialog.close(),
  }, h("div", {}, h("div", { class: "look-head" }, h("h2", { id: "dialog-title" }, title), iconButton("Close", "close", () => dialog.close(), { id: "dialog-close", autofocus: true })), content));
  document.body.append(dialog);
  dialog.showModal();
  dialog.scrollTop = 0;
}

export const field = (label, input, hint) => {
  if (hint) input.setAttribute("aria-describedby", `${input.id}-hint`);
  return h("div", { class: "field" }, h("label", { for: input.id }, label), input, hint && h("p", { class: "sub", id: `${input.id}-hint` }, hint));
};

/** A whole number, however it is typed: “1,440” is fine. */
export function whole(text, low, high) {
  const plain = text.replace(/[,\s]/g, "");
  const value = Number(plain);
  return plain !== "" && Number.isInteger(value) && value >= low && value <= high ? value : null;
}

export const number = (id, value, props = {}) =>
  h("input", { id, inputmode: "numeric", autocomplete: "off", value: String(value ?? ""), ...props });

export const activitySelect = (chosen) =>
  h("select", { id: "activity" },
    store.activities.filter((activity) => !activity.archived || activity.id === chosen)
      .map((activity) => h("option", { value: activity.id, selected: activity.id === chosen }, activity.name)));

/** The activity used last here, or else visual novels, or whatever there is. */
function usualActivity() {
  const live = store.activities.filter((activity) => !activity.archived);
  const last = live.find((activity) => activity.id === memory.read().activity);
  return (last ?? live.find((activity) => activity.builtin === "visual_novels") ?? live[0])?.id;
}

function titleField(value) {
  const input = h("input", { id: "title", value, maxlength: 500, autocomplete: "off", list: "titles", placeholder: "潮風の灯台守", autofocus: true });
  return [field("Title (optional)", input), h("datalist", { id: "titles" }, (memory.read().titles ?? []).map((title) => h("option", { value: title })))];
}

function remember(activity, title) {
  const titles = memory.read().titles ?? [];
  memory.write({ activity, titles: title ? [title, ...titles.filter((other) => other !== title)].slice(0, 20) : titles });
}

export const value = (id) => document.getElementById(id).value.trim();

/* ---------- Time ---------- */

const offsetText = (minutes) => {
  const part = (n) => String(n).padStart(2, "0");
  const size = Math.abs(minutes);
  return `${minutes < 0 ? "-" : "+"}${part(Math.floor(size / 60))}:${part(size % 60)}`;
};

/** What is wrong with the fields for time, or nothing. */
function checkTime() {
  if (document.getElementById("minutes") && whole(value("minutes"), 1, 1440) === null) {
    return "Minutes need to be a whole number from 1 to 1,440. Try 25.";
  }
  const characters = document.getElementById("characters");
  if (characters?.value.trim() && whole(characters.value, 0, 10000000) === null) {
    return "Characters need to be a whole number up to 10,000,000, or nothing.";
  }
  const start = document.getElementById("start");
  return start.validity.badInput ? ofDays("The start isn’t complete. Fill in the day and the time, or clear it.", "start") : "";
}

/** Adds time that ends now, or on another day if one is given. */
export function addTime(reload, day) {
  const minutes = number("minutes", 25);
  // If the answer gets lost, they press again. With the same key it is added only once.
  const source_key = crypto.getRandomValues(new Uint32Array(4)).join("-");
  const presets = h("div", { class: "presets", role: "group", "aria-label": "Set the minutes" }, [10, 25, 45, 60].map((n) =>
    h("button", {
      type: "button",
      class: "btn",
      onclick: () => {
        minutes.value = n;
        minutes.dispatchEvent(new Event("input", { bubbles: true }));
      },
    }, `${n} min`)));
  open({
    title: "Add Time",
    confirm: "Add Time",
    fields: [
      field("Activity", activitySelect(usualActivity())),
      titleField(""),
      field("Minutes", minutes),
      presets,
      h("details", { open: Boolean(day) }, h("summary", {}, "More Options"),
        field("Started", h("input", { id: "start", type: "datetime-local", value: day ? `${day}T20:00` : "" }), "Leave this empty for time that ends now."),
        field("Characters read (optional)", number("characters", ""))),
    ],
    check: checkTime,
    send: async () => {
      const start = value("start");
      const activity = value("activity");
      const sent = {
        activity,
        title: value("title"),
        minutes: whole(value("minutes"), 1, 1440),
        characters: value("characters") ? whole(value("characters"), 0, 10000000) : null,
        // The offset of this place on that day.
        start: start ? `${start}:00${offsetText(-new Date(start).getTimezoneOffset())}` : null,
      };
      const entry = await save("POST", "/entries", { ...sent, source_key });
      remember(activity, entry.title);
      await reload();
      // The first try had arrived, and they have typed something else since.
      const same = entry.activity_id === activity && entry.title === sent.title && entry.seconds === sent.minutes * 60
        && entry.characters === (sent.characters ?? 0) && (!start || Date.parse(entry.start) === Date.parse(sent.start));
      if (!same) note(`It was added the first time already, with ${length(entry.seconds)}.`, { label: "Edit", icon: "pencil", run: () => editEntry(entry, reload) });
    },
  });
}

export function editEntry(entry, reload) {
  const wall = entry.start.slice(0, 16);
  const minutes = String(Math.max(1, Math.round(entry.seconds / 60)));
  const running = entry.end === null;
  let startChosen = false;
  const started = h("input", { id: "start", type: "datetime-local", value: wall, oninput: () => (startChosen = true) });
  // Time that has just ended and gets longer began earlier, or it would end
  // in the future. The start moves where they can see it.
  const lengthened = (event) => {
    const n = whole(event.target.value, 1, 1440);
    if (startChosen || n === null) return;
    const late = event.target.value.trim() !== minutes && Date.parse(entry.start) + n * 60000 > now();
    started.value = late ? new Date(Date.parse(`${entry.end.slice(0, 16)}Z`) - n * 60000).toISOString().slice(0, 16) : wall;
  };
  open({
    title: running ? "Edit Timer" : "Edit Entry",
    confirm: "Save",
    fields: [
      field("Activity", activitySelect(entry.activity_id)),
      titleField(entry.title),
      field("Started", started),
      !running && field("Minutes", number("minutes", minutes, { oninput: lengthened })),
      field("Characters read", number("characters", entry.characters)),
    ],
    extra: (run) => button("Delete", "trash", () => run(() => removeEntry(entry, reload)), { class: "bad push" }),
    check: () => (value("start") ? checkTime() : ofDays("The start isn’t complete. Fill in the day and the time.", "start")),
    send: async () => {
      const changes = {};
      if (value("activity") !== entry.activity_id) changes.activity = value("activity");
      if (value("title") !== entry.title) changes.title = value("title");
      const characters = whole(value("characters") || "0", 0, 10000000);
      if (characters !== entry.characters) changes.characters = characters;
      const moved = value("start") !== wall;
      // Only what was changed is sent: a new length makes all of it count.
      if (moved) changes.start = `${value("start")}:00${entry.start.slice(19)}`;
      if (!running && (moved || value("minutes") !== minutes)) changes.minutes = whole(value("minutes"), 1, 1440);
      if (Object.keys(changes).length) {
        await save("PATCH", `/entries/${entry.id}`, changes);
        await reload();
      }
    },
  });
}

/* ---------- The timer ---------- */

export function startTimer(reload) {
  open({
    title: "Start Timer",
    confirm: "Start Timer",
    fields: [field("Activity", activitySelect(usualActivity())), titleField("")],
    send: async () => {
      const activity = value("activity");
      const entry = await save("POST", "/timer/start", { activity, title: value("title") });
      remember(activity, entry.title);
      await reload();
    },
  });
}

export async function stopTimer(reload) {
  const entry = await save("POST", "/timer/stop");
  await reload();
  // The one success message: the timer may have been started on another page,
  // hours ago, and this is the moment to correct it.
  note(`Added ${length(entry.seconds)} to ${entry.activity}.`, { label: "Edit", icon: "pencil", run: () => editEntry(entry, reload) });
}

/* ---------- Goals ---------- */

export const GOALS = {
  daily_minutes: { name: "Time each day", unit: "minutes", most: 1440 },
  weekly_minutes: { name: "Time each week", unit: "minutes", most: 10080 },
  weekly_days: { name: "Days at goal", unit: "days", most: 7, usual: 5, label: "Days, from 1 to 7" },
  daily_cards: { name: "Cards each day", unit: "cards", most: 10000, usual: 100, label: "Cards" },
  daily_characters: { name: "Characters each day", unit: "characters", most: 1000000, usual: 5000, label: "Characters" },
};
export const goalName = (goal) => GOALS[goal.kind].name + (goal.activity ? `: ${goal.activity}` : "");

function targetFields(kind, target) {
  const goal = GOALS[kind];
  if (goal.unit !== "minutes") return field(goal.label, number("target", target ?? goal.usual, { autofocus: true }));
  const all = target ?? (kind === "daily_minutes" ? 60 : 600);
  return h("div", { class: "pair" }, field("Hours", number("hours", Math.floor(all / 60), { autofocus: true })), field("Minutes", number("minutes", all % 60)));
}

function readTarget(kind) {
  const { unit, most } = GOALS[kind];
  if (unit !== "minutes") return whole(value("target"), 1, most);
  const [hours, minutes] = [whole(value("hours") || "0", 0, most / 60), whole(value("minutes") || "0", 0, most)];
  const all = hours * 60 + minutes;
  return hours !== null && minutes !== null && all >= 1 && all <= most ? all : null;
}

const checkTarget = (kind) => {
  if (readTarget(kind) !== null) return "";
  const { unit, most } = GOALS[kind];
  return unit === "minutes"
    ? `The goal needs to be whole numbers, from 1 minute to ${most / 60} hours in all.`
    : `The goal needs to be a whole number from 1 to ${num(most)}.`;
};

const STREAK = "The streak counts the days that reach this goal.";
const FROM_TODAY = "The new goal starts today. Earlier days keep the goal they had.";

export function editGoal(goal, reload) {
  const set = (target) => save("PUT", "/goals", { goals: [{ kind: goal.kind, activity: goal.activity_id, target }] });
  open({
    title: "Edit Goal",
    confirm: "Save Goal",
    fields: [
      h("p", { class: "lead" }, goalName(goal)),
      targetFields(goal.kind, goal.target),
      h("p", { class: "sub" }, goal.kind === "daily_minutes" && !goal.activity ? `${STREAK} ${FROM_TODAY}` : FROM_TODAY),
    ],
    extra: (run) => button("End Goal", "close", () => run(async () => {
      await set(null);
      await reload();
      return () => undoable(`Ended the goal “${goalName(goal)}”.`, () => set(goal.target), reload);
    }), { class: "push" }),
    check: () => checkTarget(goal.kind),
    send: async () => {
      await set(readTarget(goal.kind));
      await reload();
    },
  });
}

/** Adds a goal of a kind that isn't there yet. */
export function addGoal(goals, reload, kind = "daily_minutes") {
  const taken = (kind, activity) => goals.some((goal) => goal.kind === kind && (goal.activity_id ?? "") === activity);
  const target = h("div", { class: "target" });
  const live = store.activities.filter((activity) => !activity.archived);
  const activity = h("select", { id: "goal-activity" }, h("option", { value: "" }, "All Japanese"), live.map((activity) => h("option", { value: activity.id }, activity.name)));
  const forWhat = field("For", activity);
  const kinds = h("select", { id: "goal-kind", onchange: () => change() },
    Object.entries(GOALS).map(([key, goal]) => h("option", { value: key, selected: key === kind }, goal.name)));
  const change = () => {
    const timed = GOALS[kinds.value].unit === "minutes";
    forWhat.hidden = !timed;
    // Start on something that is still free.
    activity.value = timed ? ["", ...live.map((activity) => activity.id)].find((id) => !taken(kinds.value, id)) ?? "" : "";
    target.replaceChildren(targetFields(kinds.value));
  };
  change();
  open({
    title: "Add Goal",
    confirm: "Add Goal",
    fields: [field("Goal", kinds), forWhat, target],
    check: () => (taken(kinds.value, activity.value) ? "This goal is there already. Choose another one, or edit it on the page." : checkTarget(kinds.value)),
    send: async () => {
      await save("PUT", "/goals", { goals: [{ kind: kinds.value, activity: activity.value || null, target: readTarget(kinds.value) }] });
      await reload();
    },
  });
}

/* ---------- Titles ---------- */

export const STATUSES = { reading: "In progress", finished: "Finished", paused: "Paused", dropped: "Dropped" };
export const statusName = (title) => STATUSES[title.status];

export const changeTitle = (title, changes) => save("PATCH", `/titles/${title.id}`, changes);

export function setStatus(title, reload) {
  const today = store.today.day;
  // What comes after “in progress” is mostly the end.
  const first = title.status === "reading" ? "finished" : title.status ?? "reading";
  const usual = (status) => (status === title.status ? title.status_day : status === "finished" ? title.last_day : today);
  let dayChosen = false;
  const day = h("input", { id: "status-day", type: "date", max: today, value: usual(first), oninput: () => (dayChosen = true) });
  const label = (status) => (status === "finished" || status === "dropped" ? "On" : "Since");
  const when = field(label(first), day);
  const status = h("select", { id: "status", autofocus: true, onchange: () => {
    when.hidden = !status.value;
    when.querySelector("label").textContent = label(status.value);
    if (!dayChosen && status.value) day.value = usual(status.value);
  } }, Object.entries(STATUSES).map(([value, name]) => h("option", { value, selected: value === first }, name)), title.status && h("option", { value: "" }, "No status"));
  open({
    title: "Set Status",
    confirm: "Set Status",
    fields: [field("Status", status), when, h("p", { class: "sub" }, "A finished title becomes a milestone.")],
    check: () => (!status.value || (day.value && day.value <= today) ? "" : ofDays("The day needs to be today or an earlier one.", "status-day")),
    send: async () => {
      await changeTitle(title, status.value ? { status: status.value, day: day.value } : { status: null });
      if (status.value !== "finished") forgetNews();
      await reload();
    },
  });
}

const jiten = (name) => `https://jiten.moe/decks/media?title=${encodeURIComponent(name)}`;
/** The name has changed since the link was made. */
export const jitenFor = (name) => document.getElementById("jiten")?.setAttribute("href", jiten(name));
/** Where to look up how long a title is. */
export const onJiten = (name) => h("p", { class: "sub" }, "jiten.moe knows the length of many titles. The link opens that site and sends it this title.", h("br"),
  h("a", { class: "out", id: "jiten", href: jiten(name), target: "_blank", rel: "noreferrer" }, "Search on jiten.moe"));

export function setLength(title, reload) {
  const read = () => whole(value("length"), 1, 100000000);
  const own = title.length_source ? null : title.length;
  const { characters, volumes, source } = title.facts ?? {};
  const counted = characters > 0 && `${source.name} counted ${num(characters)}${volumes ? ` in ${num(volumes)} volumes` : ""}. If you set one here, it is used instead.`;
  open({
    title: "Set Length",
    confirm: "Set Length",
    fields: [
      field("Characters", number("length", own, { autofocus: true, placeholder: "850,000" }), "How long the whole of it is."),
      counted && h("p", { class: "sub", id: "counted" }, counted),
      source?.id !== "jiten" && onJiten(title.title),
    ],
    extra: (run) => own !== null && button("Remove", "close", () => run(async () => {
      await changeTitle(title, { length: null });
      await reload();
    }), { class: "push" }),
    check: () => (read() === null ? "The length needs to be a whole number from 1 to 100,000,000." : ""),
    send: async () => {
      await changeTitle(title, { length: read() });
      await reload();
    },
  });
}

const join = (title, other) => save("POST", `/titles/${title.id}/join`, { title: other.id });
const split = (name) => save("POST", `/titles/${name.id}/split`);

/** Says what was done, and offers the opposite. */
function undoable(text, undo, reload) {
  note(text, { label: "Undo", run: async () => {
    await undo();
    await reload();
  } });
}

export function joinTitle(title, reload) {
  const which = h("select", { id: "other", autofocus: true }, h("option", { value: "" }, "Loading…"));
  // The others come into the open dialog.
  let others = [];
  get("/titles").then(({ titles, only_cards }) => {
    others = [...titles, ...only_cards].filter((other) => other.id !== title.id).sort((a, b) => a.title.localeCompare(b.title, "ja"));
    which.replaceChildren(h("option", { value: "" }, others.length ? "Choose a title" : "There is no other title"),
      ...others.map((other) => h("option", { value: other.id }, `${other.title} (${other.activity}, ${dayShort(other.last_day)})`)));
  }, (problem) => {
    which.replaceChildren(h("option", { value: "" }, "No titles came"));
    frame.say(problem.message);
  });
  const frame = open({
    title: "Join Titles",
    confirm: "Join",
    fields: [field("The same title under another name", which),
      h("p", { class: "sub" }, `It becomes a part of “${title.title}”, which keeps its name, and all its time counts as ${title.activity}.`)],
    // Nothing is wrong before they have chosen, but there is nothing to send.
    check: () => (which.value ? "" : "Choose the title to join first."),
    send: async () => {
      const other = others.find((other) => other.id === which.value);
      await join(title, other);
      await reload();
      undoable(`Joined ${other.title}.`, () => split(other), reload);
    },
  });
}

export async function splitTitle(title, name, reload) {
  await split(name);
  await reload();
  undoable(`Split off ${name.title}.`, () => join(title, name), reload);
}

/* ---------- Settings ---------- */

export const COLOURS = ["Blue", "Orange", "Aqua", "Yellow", "Magenta", "Green", "Violet", "Grey"];

/** Renames and recolours an activity, or adds one. */
export function editActivity(activity, reload) {
  const free = COLOURS.findIndex((_, slot) => store.activities.every((other) => other.colour !== slot));
  const chosen = activity?.colour ?? Math.max(free, 0);
  open({
    title: activity ? "Edit Activity" : "Add Activity",
    confirm: activity ? "Save" : "Add Activity",
    fields: [
      field("Name", h("input", { id: "name", value: activity?.name ?? "", maxlength: 60, autocomplete: "off", placeholder: "Podcasts", autofocus: true })),
      h("fieldset", { class: "colours" }, h("legend", {}, "Colour"), COLOURS.map((name, slot) =>
        h("label", { class: `c${slot}` }, h("input", { type: "radio", name: "colour", value: slot, checked: slot === chosen }), h("i", {}, icon("check", 16)), h("span", {}, name)))),
    ],
    check: () => (value("name") ? "" : "The activity needs a name, such as “Podcasts”."),
    send: async () => {
      const body = { name: value("name"), colour: Number(document.querySelector("input[name=colour]:checked").value) };
      await (activity ? save("PATCH", `/activities/${activity.id}`, body) : save("POST", "/activities", body));
      await reload();
    },
  });
}

/** Deletes the text of all lines, which can't be undone. */
export function deleteLines(lines, reload) {
  open({
    title: "Delete the Text",
    confirm: "Delete",
    danger: true,
    fields: h("p", {}, `The text of ${count(lines, "line", "lines")} goes. How often you met each word stays. This can’t be undone, and backups made before still have the text.`),
    send: async () => {
      const { note: text } = await save("DELETE", "/lines");
      await reload();
      note(text);
    },
  });
}

/** Asks first, because a revoked token can't be brought back. */
export function revokeDevice(device, reload) {
  open({
    title: "Revoke Token",
    confirm: "Revoke",
    danger: true,
    fields: h("p", {}, `The token of “${device.name}” stops working. What was sent with it stays. This can’t be undone. Apps that send without a token aren’t stopped by it.`),
    send: async () => {
      await save("POST", `/devices/${device.id}/revoke`);
      await reload();
    },
  });
}
