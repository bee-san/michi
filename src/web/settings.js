// Settings: how it looks, when days start, activities, where data comes from,
// and how apps and bots call.

import { asks } from "./asks.js";
import { button, change, choices, count, dayShort, get, h, icon, iconButton, moment, num, store } from "./kit.js";
import { note, sign, swatch } from "./parts.js";
import { COLOURS, deleteLines, editActivity, revokeDevice } from "./dialogs.js";
import { askToMove, place, zoneField } from "./timezone.js";

const NAMES = { anki: "Anki", gsm: "GameSentenceMiner", telly: "Telly", lfg: "LearnFromGames", bsm: "LearnFromGames Desktop", gromit: "Gromit Reader", tidepool: "Tidepool" };
const FILES = { gsm: "gsm.db", telly: "telly-log.sqlite", lfg: "its database", bsm: "bsm.db", gromit: "reading-log.sqlite", tidepool: "tidepool.db" };

/** What is being saved. One change goes out after the other, so that the last one they made
 * is the one that stays. */
let saving = Promise.resolve();
let last;
/** The last change of each control. */
const lastOf = new WeakMap();

/** A switch, or a list to choose from, as the server has it. */
function settle(control) {
  if (control.localName === "select") for (const option of control.options) option.selected = option.defaultSelected;
  else control.checked = control.defaultChecked;
}

/** Does something, and says so if it can't. `control` shows it already, and goes back then. */
function attempt(act, reload, control) {
  const mine = (last = {});
  if (control) lastOf.set(control, mine);
  return (saving = saving.then(async () => {
    try {
      await act();
    } catch (problem) {
      if (control && mine === lastOf.get(control)) settle(control);
      note(problem.message);
    }
    if (mine === last) await reload();
  }));
}

/** For `onchange`: saves what they chose. `value` reads it from the control. */
const saves = (path, name, reload, value = (control) => control.checked) => ({ target }) => {
  const body = { [name]: value(target) };
  attempt(() => change("PATCH", path, body), reload, target);
};

const row = (lead, name, lines, ...actions) =>
  h("li", { class: "setting" }, lead, h("span", { class: "what" }, h("b", {}, name), lines.filter(Boolean).map((line) => (line instanceof Node ? line : h("span", { class: "sub" }, line)))), h("span", { class: "does" }, actions));

/** One thing to settle: what it is, and next to that how. */
const part = (id, name, about, ...content) =>
  h("section", { class: "panel part", id }, h("div", {}, h("h2", {}, name), about && h("p", { class: "sub" }, about)), h("div", {}, content));

/* ---------- Look and days ---------- */

const looks = () => part("looks", "Look", "For this browser only.",
  choices("look", "Look", [["system", "Follow System"], ["light", "Light"], ["dark", "Dark"]], window.look.chosen(), window.look.choose));

const days = (settings, reload) => part("day-start", "Days", null,
  h("div", { class: "day-fields" },
    h("div", { class: "field" }, h("label", { for: "rollover" }, "A new day starts at"),
      h("select", {
        id: "rollover",
        "aria-describedby": "rollover-hint",
        onchange: saves("/settings", "rollover_hour", reload, ({ value }) => Number(value)),
      }, Array.from({ length: 24 }, (_, hour) => h("option", { value: hour, selected: hour === settings.rollover_hour }, `${String(hour).padStart(2, "0")}:00`))),
      h("p", { class: "sub", id: "rollover-hint" }, "Time before that belongs to the evening before. A change applies to earlier days too.")),
    zoneField(settings.time_zone, reload)),
  moved(settings, reload));

/** After a flight the clock of this device shows another time than Michi's.
 * Nothing is offered as long as the two agree. */
function moved(settings, reload) {
  const here = Intl.DateTimeFormat().resolvedOptions().timeZone;
  const theirs = Date.parse(`${store.today.now.slice(0, 19)}Z`) - Date.parse(store.today.now);
  if (!here || theirs === -new Date(store.today.now).getTimezoneOffset() * 60000) return null;
  return h("div", { class: "moved", id: "moved" },
    h("p", {}, `This device is on ${place(here)} time, and your days are on ${place(settings.time_zone)} time.`),
    button(`Use ${place(here)} From Now`, null, () => askToMove(settings.time_zone, here, reload), { id: "use-zone" }));
}

/* ---------- Covers ---------- */

const covers = (settings, reload) => part("covers", "Covers and Facts", null,
  h("label", { class: "switch" },
    h("span", { class: "what" }, h("b", {}, "Look up new titles"), h("span", { class: "sub" }, "Sends the name of a novel, game, show or book to Jiten and, if that isn’t enough, to VNDB, TVmaze or Open Library. Nothing else from your log goes out.")),
    h("input", { type: "checkbox", role: "switch", id: "look-up", checked: settings.look_up, onchange: saves("/settings", "look_up", reload) })),
  settings.look_up && h("label", { class: "switch" },
    h("span", { class: "what" }, h("b", {}, "Include explicit covers"), h("span", { class: "sub" }, "Also takes covers that are rated sexual or violent, or that nobody has rated.")),
    h("input", { type: "checkbox", role: "switch", id: "explicit-covers", checked: settings.explicit_covers, onchange: saves("/settings", "explicit_covers", reload) })),
  h("p", { class: "sub" }, "When it is off, the covers that are here stay."),
  h("ul", { class: "links", "aria-label": "Sites" }, [["Jiten", "https://jiten.moe"], ["VNDB", "https://vndb.org"], ["TVmaze", "https://www.tvmaze.com"], ["Open Library", "https://openlibrary.org"]].map(([name, url]) =>
    h("li", {}, h("a", { class: "out", href: url, target: "_blank", rel: "noreferrer" }, name)))));

/* ---------- The text of lines ---------- */

/** Says who can read them next to the switch, since that is what decides it. */
function lines({ keep, lines, first_day, last_day }, reload) {
  const again = async (event) => {
    const pressed = event.currentTarget;
    pressed.disabled = true;
    note(`Counting the words in ${count(lines, "line", "lines")} again…`);
    let text;
    try {
      ({ note: text } = await change("POST", "/lines/recount"));
    } catch (problem) {
      text = problem.message;
    }
    await reload();
    note(text);
  };
  const kept = lines > 0 && `${count(lines, "line is", "lines are")} kept, ${first_day === last_day ? `from ${dayShort(first_day)}` : `from ${dayShort(first_day)} to ${dayShort(last_day)}`}.`;
  return part("lines", "Lines You Read", null,
    h("label", { class: "switch" },
      h("span", { class: "what" }, h("b", {}, "Keep the text of lines"), h("span", { class: "sub" }, "Shows a word in the sentences you met it in. Pictures and sound aren’t kept.")),
      h("input", { type: "checkbox", role: "switch", id: "keep-lines", checked: keep, "aria-describedby": "lines-who", onchange: saves("/settings", "keep_lines", reload) })),
    h("p", { id: "lines-who" }, "Anyone who can open this Michi can read the lines, and they are in its backups."),
    h("p", { class: "sub", id: "lines-kept" }, lines
      ? [kept, !keep && " New ones aren’t kept any more. These stay until you delete them."]
      : keep && ["None yet. They come with the next lines from LearnFromGames, if “Send the text of lines” is on there, and with a file in ", h("a", { class: "out", href: "/charts?show=words" }, "Charts, Words"), ". For the lines from before, choose a file again that you have sent already."]),
    lines > 0 && [h("div", { class: "ways" }, button("Count Words Again", "reload", again, { id: "recount" }), button("Delete the Text", "trash", () => deleteLines(lines, reload), { id: "delete-lines", class: "bad" })),
      h("p", { class: "sub", id: "lines-backups" }, "Count again after an update that finds words better. Backups made before you delete the text still have it, until they are deleted too.")]);
}

/* ---------- Achievements ---------- */

const achievements = (settings, reload) => part("achievements", "Achievements", null,
  h("label", { class: "switch" },
    h("span", { class: "what" }, h("b", {}, "Show achievements"), h("span", { class: "sub" }, "On Goals, and as a note on Today when you earn one. What you have earned stays while they are hidden.")),
    h("input", { type: "checkbox", role: "switch", id: "show-earned", checked: settings.achievements, onchange: saves("/settings", "achievements", reload) })));

/* ---------- Activities ---------- */

function activities(reload) {
  const line = (activity) => {
    const archive = (archived) => attempt(() => change("PATCH", `/activities/${activity.id}`, { archived }), reload);
    return row(sign(activity), activity.name, [h("span", { class: "sub colour" }, swatch(activity.colour), `${COLOURS[activity.colour]} in charts`)],
      iconButton(`Edit ${activity.name}`, "pencil", () => editActivity(activity, reload), { class: "quiet", id: `activity-${activity.id}` }),
      activity.archived
        ? button("Bring Back", "undo", () => archive(false), { "aria-label": `Bring back ${activity.name}`, id: `archive-${activity.id}` })
        : iconButton(`Archive ${activity.name}`, "archive", () => archive(true), { class: "quiet", id: `archive-${activity.id}` }));
  };
  const old = store.activities.filter((activity) => activity.archived);
  return part("activities", "Activities", "An archived activity keeps its time and is no longer offered for new entries.",
    h("ul", { class: "settings" }, store.activities.filter((activity) => !activity.archived).map(line)),
    button("Add Activity", "add", () => editActivity(null, reload), { id: "add-activity" }),
    old.length > 0 && h("details", { id: "archived" }, h("summary", {}, `Archived Activities (${old.length})`), h("ul", { class: "settings" }, old.map(line))));
}

/* ---------- Where data comes from ---------- */

const STATUS = {
  ok: ["check", "ok", "Works"],
  error: ["warning", "bad", "Needs attention"],
  never: ["none", "sub", "Nothing yet"],
};

/** Says what a reading did, next to its source: the page looks the same if
 * there was nothing new. */
function said({ added, updated, problems }) {
  const parts = [added && `${num(added)} added`, updated && `${num(updated)} updated`].filter(Boolean);
  const first = parts.length ? `${parts.join(", ")}.` : "Nothing new.";
  return problems.length ? `${first} ${count(problems.length, "row", "rows")} left out: ${problems[0]}` : first;
}

function sources(all, reload) {
  const line = (source) => {
    const name = NAMES[source.source];
    const [sign, tone, word] = STATUS[source.status];
    const read = async (button, body) => {
      button.disabled = true;
      note(`Reading ${name}…`);
      let text;
      try {
        text = `${name}: ${said(await change("POST", `/ingest/${source.source}`, body))}`;
      } catch (problem) {
        text = problem.message;
      }
      await reload();
      note(text);
    };
    const upload = h("input", {
      type: "file",
      class: "vh",
      tabindex: -1,
      "aria-hidden": "true",
      onchange: (event) => {
        const [file] = event.target.files;
        if (!file) return;
        const body = new FormData();
        body.append("file", file);
        read(event.target.nextElementSibling, body);
      },
    });
    const act = source.source === "anki"
      ? button("Read Now", "reload", (event) => read(event.currentTarget), { id: "read-anki", "aria-label": "Read Anki now" })
      : [upload, button("Upload File", "upload", (event) => event.currentTarget.previousElementSibling.click(), { id: `upload-${source.source}`, "aria-label": `Upload file from ${name}` })];
    return row(null, name, [
      h("span", { class: `state ${tone}` }, icon(sign, 18), word),
      // The server writes it for bots too, with the date in numbers.
      source.detail?.replace(/\d{4}-\d\d-\d\d/g, dayShort) ?? (source.source === "anki" ? "Your reviews are here within 15 minutes after Anki syncs." : `Send its data from the app, or upload ${FILES[source.source]}.`),
      source.checked_at && `Last read ${moment(source.checked_at)}`,
    ], act);
  };
  return part("sources", "Sources", null,
    // What needs a hand comes first.
    h("ul", { class: "settings" }, all.toSorted((a, b) => (b.status === "error") - (a.status === "error")).map(line)));
}

function decks(all, reload) {
  if (!all.length) return null;
  const out = all.filter((deck) => !deck.counts).length;
  return part("deck-choice", "Anki Decks", "Reviews in a deck that is switched off don’t count. A change shows within 15 minutes.",
    h("details", { id: "decks" }, h("summary", {}, `${count(all.length, "Deck", "Decks")}${out ? ` (${out} Left Out)` : ""}`),
    h("ul", { class: "settings decks" }, all.map((deck) => h("li", {}, h("label", { class: "switch" },
      h("span", { class: "what" }, h("b", {}, deck.name.replaceAll("::", " › ")), h("span", { class: "sub" }, count(deck.cards, "card", "cards"))),
      h("input", { type: "checkbox", role: "switch", id: `deck-${deck.id}`, checked: deck.counts, onchange: saves(`/anki/decks/${deck.id}`, "counts", reload) })))))));
}

/** Which field of a note has the word, for the kanji and the words in Charts. */
function wordFields(all, reload) {
  if (!all.length) return null;
  const line = (kind) => {
    const id = `word-field-${kind.id}`;
    const says = kind.waits ? "Shows within 15 minutes." : kind.examples.length ? `Such as ${kind.examples.join(", ")}` : kind.field === null ? "Its notes add no words." : "No word was found in this field.";
    return h("li", { class: "word-field" }, h("label", { for: id }, h("b", { class: "theirs" }, kind.name), h("span", { class: "sub" }, count(kind.notes, "note", "notes"))),
      h("div", {}, h("select", { id, "aria-describedby": `${id}-hint`, onchange: saves(`/anki/note-types/${kind.id}`, "field", reload, ({ value }) => (value === "" ? null : kind.fields[Number(value)])) },
        h("option", { value: "", selected: kind.field === null }, "No Field"),
        kind.fields.map((name, i) => h("option", { value: String(i), selected: name === kind.field }, name))),
      h("p", { class: "sub", id: `${id}-hint` }, says)));
  };
  return part("word-fields", "Words on Cards", "Which field has the word. Choose another one if the words below it are wrong.",
    h("details", { id: "note-types" }, h("summary", {}, count(all.length, "Note Type", "Note Types")), h("ul", { class: "settings" }, all.map(line))));
}

/* ---------- Devices ---------- */

function devices(all, reload) {
  const live = all.filter((device) => !device.revoked_at);
  const gone = all.filter((device) => device.revoked_at);
  return part("devices", "Devices", null,
    h("p", {}, "Apps need no key. The address to enter in them is ", h("code", { class: "address" }, location.origin), "."),
    live.length > 0 && [h("h3", {}, "With a Token"),
      h("p", { class: "sub" }, "For bots. Each can be stopped alone."),
      h("ul", { class: "settings" }, live.map((device) => row(null, device.name, [
        device.last_seen_at ? `Last seen ${moment(device.last_seen_at)}` : "Never seen",
        `Added ${moment(device.created_at)}`,
        device.read_only && "Can only read",
      ], button("Revoke", "close", () => revokeDevice(device, reload), { class: "bad", id: `revoke-${device.id}`, "aria-label": `Revoke the token of ${device.name}` }))))],
    gone.length > 0 && h("details", { id: "revoked" }, h("summary", {}, `Revoked Tokens (${gone.length})`),
      h("ul", { class: "settings" }, gone.map((device) => row(null, device.name, [`Revoked ${moment(device.revoked_at)}`])))));
}

export async function view({ reload }) {
  const [settings, { sources: from }, { devices: known }, { decks: all }, { note_types: kinds }, health, text] = await Promise.all(Object.values(asks("/settings")).map(get));
  return [
    looks(),
    days(settings, reload),
    activities(reload),
    achievements(settings, reload),
    covers(settings, reload),
    sources(from, reload),
    decks(all, reload),
    wordFields(kinds, reload),
    lines(text, reload),
    devices(known, reload),
    h("p", { class: "sub" }, `Michi ${health.version}`),
  ];
}
