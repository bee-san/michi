// The cover of a title and what is known about it: how both look, and the
// dialog to choose them. docs/COVERS.md has the rules.

import { button, call, change, count, get, h, icon, num, plain, store } from "./kit.js";
import { facts, inJapanese, note, toneOf } from "./parts.js";
import { STATUSES, field, open } from "./dialogs.js";

/** The cover, or a calm one made from the title. Next to the name, the picture
 * says nothing new to a screen reader, so its text is empty there. */
export function cover(title, size = "large", { alt = "" } = {}) {
  const activity = store.activity(title.activity_id);
  const made = () => h("div", { class: `cover made ${toneOf(activity)}`, "aria-hidden": "true" },
    h("span", inJapanese(title.title), title.title), icon(activity?.builtin ?? "other", 24));
  if (!title.cover) return made();
  const { width, height, small, medium } = title.cover;
  const picture = h("img", { class: "cover", loading: "lazy", decoding: "async", width, height, alt,
    // On the shelf the browser takes the one that is sharp enough.
    ...(size === "medium" && { srcset: `${small} 200w, ${medium} 400w`, sizes: "(max-width: 699px) 44vw, 180px",
      // As wide as a place of 2 to 3 allows, so that all of them stand on one line.
      style: { width: `${Math.min(100, (150 * width) / height).toFixed(1)}%` } }),
    src: title.cover[size] });
  picture.addEventListener("error", () => picture.replaceWith(made()));
  return picture;
}

const out = (name, url) => h("a", { class: "out", href: url, target: "_blank", rel: "noreferrer" }, name);

/** “Facts and cover from VNDB”, with a link to it and to its licence. */
function credit(title) {
  const from = (what, { name, url, licence }) => [h("span", {}, `${what} from`), url ? out(name, url) : h("span", {}, name), licence && out(licence.name, licence.url)];
  const [about, picture] = [title.facts?.source, title.cover?.source];
  // Jiten's licence is for its facts, and not for its covers.
  const alike = about && picture && about.id === picture.id && about.licence?.url === picture.licence?.url;
  const lines = alike ? [from("Facts and cover", { ...about, url: about.url ?? picture.url })]
    : [about && from("Facts", about), picture && from("Cover", picture)].filter(Boolean);
  return lines.map((line) => h("p", { class: "sub credit" }, line));
}

/** The same as one line of text, for Today. The page of the title has the links. */
export function creditText(title) {
  const from = (what, source) => source && `${what} from ${source.name}${source.licence ? ` (${source.licence.name})` : ""}`;
  const text = [from("Facts", title.facts?.source), from("cover", title.cover?.source)].filter(Boolean).join(", ");
  return text && h("p", { class: "sub credit-line" }, `${text[0].toUpperCase()}${text.slice(1)}`);
}

/** The titles whose description is open, so that it stays so when Today reads
 * its numbers again. */
const unfolded = new Set();

/** What a site says is its text, so it is marked as not Michi's own. */
export function description(title, short = 260) {
  const text = title.facts.description;
  const words = h("p", { class: "theirs words", id: "description", ...inJapanese(text) }, plain(text.replace(/\n\s*\n/g, "\n")));
  if (text.length < short) return words;
  const more = button("Read More", null, () => {
    unfolded.has(title.id) ? unfolded.delete(title.id) : unfolded.add(title.id);
    show();
  }, { id: "description-more", class: "plain", "aria-controls": "description" });
  const show = () => {
    const open = unfolded.has(title.id);
    words.classList.toggle("folded", !open);
    more.setAttribute("aria-expanded", String(open));
    more.querySelector("span").textContent = open ? "Read Less" : "Read More";
  };
  show();
  return [words, h("div", {}, more)];
}

/** Its names in Japanese, rōmaji and English, apart from the one it has here. */
export function otherNames({ title, facts: known }) {
  const names = known ? [...new Set([known.japanese, known.romaji, known.english, known.name])].filter((name) => name && name !== title) : [];
  return names.map((name) => h("p", { class: "theirs other-name", ...inJapanese(name) }, plain(name)));
}

const small = (text) => text.replace(/^[A-Z](?=[a-z])/, (letter) => letter.toLowerCase());

/** “Visual novel, in progress, 2018, average Japanese”. */
export function kinds({ facts, activity, status }) {
  const known = facts && [facts.released?.slice(0, 4), facts.difficulty && `${small(facts.difficulty.name)} Japanese`, facts.volumes && count(facts.volumes, "volume", "volumes")];
  return [facts?.type ?? activity, status && small(STATUSES[status]), known].flat().filter(Boolean).join(", ");
}

/** “732,095 characters”, or “1,648,546 characters in 17 volumes”. */
const lengthOf = ({ characters, volumes }) => (characters > 0 ? `${count(characters, "character", "characters")}${volumes ? ` in ${count(volumes, "volume", "volumes")}` : ""}` : null);

export function about(title, reload) {
  const known = title.facts;
  const text = !known && (title.suggestions
    ? `${num(title.suggestions)} ${title.suggestions === 1 ? "title" : "titles"} found that could be this one. Choose it, and its cover and facts appear here.`
    : "Search for this title, or choose a picture of your own.");
  return h("section", { class: "panel about", "aria-labelledby": "about" }, h("h2", { id: "about" }, "About"),
    text && h("p", { class: "empty" }, text),
    known?.description && description(title),
    known?.genres.length > 0 && h("ul", { class: "pills theirs", "aria-label": "Genres" }, known.genres.map((genre) => h("li", {}, genre))),
    known && facts(known.type && ["Type", known.type], known.released && ["Released", known.released.slice(0, 4)], known.author && ["Author", known.author],
      known.characters > 0 && ["Length", num(known.characters), known.volumes ? `characters in ${num(known.volumes)} volumes` : "characters"],
      known.difficulty && ["Difficulty", known.difficulty.name, `${num(known.difficulty.level)} of 5`]),
    known?.links.length > 0 && h("ul", { class: "links theirs", "aria-label": "Links" }, known.links.map((link) => h("li", {}, out(link.name, link.url)))),
    h("div", {}, credit(title), known?.own.length > 0 && h("p", { class: "sub", id: "own-facts" }, `Fixed here: ${known.own.map((name) => FIXABLE[name][0].toLowerCase()).join(", ")}.`)),
    h("div", { class: "ways" }, button("Choose Cover", "picture", () => chooseCover(title, reload), { id: "choose-cover" }),
      button("Fix Facts", "pencil", () => fixFacts(title, reload), { id: "fix-facts" })));
}

/* ---------- Fixing ---------- */

/** What was chosen or fixed last can be taken back, also after the page was closed. */
const undo = (title, reload) => ({ label: "Undo", run: async () => {
  await change("POST", `/titles/${title.id}/facts/undo`);
  await reload();
} });

const FIXABLE = {
  japanese: ["Japanese name", 300],
  romaji: ["Rōmaji name", 300],
  english: ["English name", 300],
  type: ["Type", 40],
  author: ["Author", 200],
  released: ["Released", 20],
  description: ["Description", 4000],
};

/** Theirs lie over those of the source, which can be brought back. */
function fixFacts(title, reload) {
  const known = title.facts ?? {};
  const was = Object.fromEntries(Object.keys(FIXABLE).map((name) => [name, known[name] ?? ""]));
  const inputs = Object.entries(FIXABLE).map(([name, [label, maxlength]]) => [name, label, h(name === "description" ? "textarea" : "input", { id: `fact-${name}`, maxlength, autocomplete: "off", rows: name === "description" && 5, value: was[name], placeholder: name === "released" ? "2018" : name === "type" ? "Visual novel" : undefined })]);
  const place = Object.fromEntries(inputs.map(([name, label, input]) => [name, field(label, input)]));
  // A line break is written differently in a field.
  const changes = () => Object.fromEntries(inputs.map(([name, , input]) => [name, input.value.trim()]).filter(([name, text]) => text !== was[name].replace(/\r\n?/g, "\n").trim()));
  const save = async (fields, text) => {
    await change("PATCH", `/titles/${title.id}/facts`, fields);
    await reload();
    note(text, undo(title, reload));
  };
  open({
    title: "Fix Facts",
    confirm: "Save",
    wide: true,
    fields: [
      h("p", { class: "sub" }, known.source ? `What you type is shown in place of what ${known.source.name} says. Clear a field to hide it.` : "Fill in what you know. The rest can stay empty."),
      place.japanese, h("div", { class: "pair" }, place.romaji, place.english), h("div", { class: "pair" }, place.type, place.released), place.author, place.description,
    ],
    extra: (run) => known.own?.length > 0 && button(known.source ? `Use Those of ${known.source.name}` : "Remove All", "undo",
      () => run(() => save(Object.fromEntries(known.own.map((name) => [name, null])), known.source ? `The facts are those of ${known.source.name} again.` : "Removed what was filled in.")),
      { class: "push", id: "facts-reset" }),
    send: async () => {
      const fields = changes();
      if (Object.keys(fields).length) await save(fields, "Saved the facts.");
    },
  });
}

/* ---------- Choosing ---------- */

const SITES = { jiten: "Jiten: all kinds", vndb: "VNDB: visual novels and games", tvmaze: "TVmaze: shows", openlibrary: "Open Library: books" };

export function chooseCover(title, reload) {
  const path = `/titles/${title.id}`;
  let found = [];
  const place = h("div", { class: "found" });
  const tally = h("p", { class: "sub", role: "status", id: "found-tally" });
  let frame;
  /** Does one thing, and closes the dialog if it worked. */
  const act = async (work, text) => {
    frame.busy(true);
    try {
      await work();
      frame.close();
      await reload();
      note(text, undo(title, reload));
    } catch (problem) {
      frame.say(problem.message);
    } finally {
      frame.busy(false);
    }
  };
  const choice = ({ source, id, picture, marked, facts: known }) => {
    const lines = [[known.type, known.released?.slice(0, 4)].filter(Boolean).join(", "), known.author, known.japanese !== known.name && known.japanese, lengthOf(known)].filter(Boolean);
    const why = marked === "not rated" ? "Nobody has rated its cover yet." : `Its cover is marked as ${marked}.`;
    return h("li", {}, h("button", { type: "button", class: "choice", id: `take-${id}`, onclick: () => act(() => change("PUT", `${path}/facts`, { source, id }), `Chose ${known.name}.`) },
      picture ? h("img", { class: "cover", src: picture, alt: "" }) : h("span", { class: "cover none" }, icon("picture", 24)),
      h("span", { class: "what theirs" }, h("b", inJapanese(known.name), known.name), lines.map((line) => h("span", { class: "sub", ...inJapanese(line) }, line)),
        marked && h("span", { class: "sub" }, why))));
  };
  const draw = (searched) => {
    tally.textContent = found.length ? "Which one is it?" : searched ? "Nothing found. Try another name, such as the Japanese one." : "";
    place.replaceChildren(...(found.length ? [h("ul", {}, found.map(choice))] : []));
  };
  /** Those that were found before. They come into the open dialog, unless a search was quicker. */
  let earlier = title.suggestions > 0;
  if (earlier) {
    tally.textContent = "Loading…";
    // Not the field, or a phone brings its keyboard up.
    tally.tabIndex = -1;
    tally.setAttribute("autofocus", "");
    get(`${path}/suggestions`).then((answer) => {
      if (!earlier) return;
      found = answer.suggestions;
      draw(false);
      if (document.activeElement === tally) place.querySelector("button")?.focus();
    }, (problem) => earlier && (tally.textContent = problem.message));
  }
  const words = h("input", { id: "cover-search", autocomplete: "off", enterkeyhint: "search", maxlength: 200, value: title.title, autofocus: !earlier });
  const site = h("select", { id: "cover-site" }, Object.entries(SITES).map(([value, name]) => h("option", { value }, name)));
  const upload = h("input", { type: "file", class: "vh", tabindex: -1, "aria-hidden": "true", id: "cover-file", accept: "image/jpeg,image/png,image/webp", onchange: (event) => {
    const [file] = event.target.files;
    if (!file) return;
    const body = new FormData();
    body.append("file", file);
    event.target.value = "";
    act(() => change("PUT", `${path}/cover`, body), "This is the cover now.");
  } });
  frame = open({
    title: "Choose Cover",
    confirm: "Search",
    cancel: "Close",
    wide: true,
    fields: [
      tally, place,
      h("div", { class: "pair" }, field("Search for", words), field("On", site)),
      h("p", { class: "sub" }, "Only these words are sent to that site. If Jiten finds visual novels, their IDs are sent to VNDB."),
      h("div", { class: "ways", role: "group", "aria-label": "Other ways" }, upload,
        button("Upload Picture", "upload", () => upload.click(), { id: "cover-upload" }),
        button("No Cover", "close", () => act(() => change("DELETE", `${path}/cover`), "No cover, until you choose one."), { id: "cover-none" }),
        (earlier || title.facts) && button("None of These", "none", () => act(() => change("PUT", `${path}/facts`, { source: null }), "Left without facts, and not looked up again."), { id: "facts-none" })),
    ],
    check: () => (words.value.trim() ? "" : "Type a name to search for."),
    send: async () => {
      earlier = false;
      tally.textContent = "Searching…";
      try {
        ({ suggestions: found } = await call("POST", `${path}/suggestions`, { search: words.value.trim(), source: site.value }));
      } catch (problem) {
        draw(false);
        throw problem;
      }
      draw(true);
      place.scrollIntoView({ block: "nearest" });
      return false;
    },
  });
}
