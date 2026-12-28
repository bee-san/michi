// Finds in the code what there is to time: each place that makes something to press, choose or
// type in, each page and its views, each call of the API, and each tool for bots. bench.mjs
// compares that with its list, so nothing new is left out without a word.

import { readFileSync, readdirSync } from "node:fs";

const root = new URL("..", import.meta.url).pathname;
const read = (path) => readFileSync(root + path, "utf8");

/** Where the string, template, comment or regular expression that begins at `i` ends. */
function skip(text, i) {
  const sign = text[i];
  if (text.startsWith("//", i)) return text.indexOf("\n", i);
  if (text.startsWith("/*", i)) return text.indexOf("*/", i) + 2;
  if (sign === "`") {
    for (i++; text[i] !== "`"; i++) {
      if (text[i] === "\\") i++;
      else if (text.startsWith("${", i)) i = close(text, i + 1) - 1;
    }
    return i + 1;
  }
  const inClass = { on: false };
  for (i++; text[i] !== sign || inClass.on; i++) {
    if (text[i] === "\\") i++;
    else if (sign === "/") inClass.on = text[i] === "[" || (inClass.on && text[i] !== "]");
  }
  return i + 1;
}

/** Whether something begins at `i` that isn't code. After a value, “/” divides. */
const isText = (text, i) => "\"'`".includes(text[i]) || text.startsWith("//", i) || text.startsWith("/*", i)
  || (text[i] === "/" && /(^|[(,=:[!&|?{};>\n]|return)\s*$/.test(text.slice(Math.max(0, i - 10), i)));

/** The place after the bracket that closes the one at `i`. */
function close(text, i) {
  for (let depth = 0; i < text.length;) {
    if (isText(text, i)) {
      i = skip(text, i);
      continue;
    }
    if ("([{".includes(text[i])) depth++;
    else if (")]}".includes(text[i]) && --depth === 0) return i + 1;
    i++;
  }
  throw Error("A bracket isn't closed");
}

/** The parts between two brackets, `text[i]` being the first one. */
function parts(text, i) {
  const end = close(text, i) - 1;
  const found = [];
  let from = ++i;
  while (i < end) {
    if (isText(text, i)) i = skip(text, i);
    else if ("([{".includes(text[i])) i = close(text, i);
    else if (text[i++] === ",") {
      found.push(text.slice(from, i - 1).trim());
      from = i;
    }
  }
  return [...found, text.slice(from, end).trim()].filter(Boolean);
}

/** `{ id: "add", class: "x" }` as a map of the code of each value. */
function props(code) {
  if (!code?.startsWith("{")) return {};
  return Object.fromEntries(parts(code, 0).map((part) => {
    const [, name, value] = part.match(/^"?([\w-]+)"?\s*:\s*([\s\S]*)$/) ?? [null, part, part];
    return [name, value];
  }));
}

const short = (code) => {
  const one = code.replace(/\s+/g, " ").replace(/^"([^"]*)"$/, "$1");
  return one.length > 70 ? `${one.slice(0, 69)}…` : one;
};

/** What can be pressed, chosen or typed in, by the tag that makes it. */
const TAGS = ["a", "button", "select", "input", "textarea", "summary"];
/** Functions that make one, with where their name stands. */
const MAKERS = {
  button: ([label]) => [label],
  iconButton: ([label]) => [label],
  choices: ([name]) => [name],
  pager: ([, before, after]) => [before, after].map((arrow) => (arrow.startsWith("[") ? parts(arrow, 0)[0] : arrow)),
  number: ([id]) => [id],
  dateField: ([id]) => [id],
};

/** Every place in a script that makes one, as “file: kind name”. */
export function controlsIn(file, text) {
  const found = [];
  const calls = /(?<![\w.$])(h|svg|button|iconButton|choices|pager|number|dateField|createElement)\(|role: "(slider|listbox|radiogroup|combobox)"/g;
  for (const match of text.matchAll(calls)) {
    const [whole, call, role] = match;
    const line = text.slice(text.lastIndexOf("\n", match.index) + 1, match.index);
    if (/^\s*(\/\/|\*|\/\*\*)/.test(line) || /function $/.test(line)) continue;
    if (role) {
      let open = text.lastIndexOf("{", match.index);
      while (close(text, open) < match.index) open = text.lastIndexOf("{", open - 1);
      const { id, "aria-label": label } = props(text.slice(open, close(text, open)));
      found.push([role, id ?? label]);
      continue;
    }
    const given = parts(text, match.index + whole.length - 1);
    if (call === "svg" || !given.length) continue;
    if (call in MAKERS) {
      for (const name of MAKERS[call](given)) found.push([call === "pager" ? "arrow" : call, name]);
      continue;
    }
    const tag = given[0].match(/^"(\w+)"$/)?.[1];
    if (tag && !TAGS.includes(tag)) continue;
    const { id, "aria-label": label, name, href, class: kind } = props(given[1]);
    found.push([tag ?? `tag ${given[0]}`, id ?? label ?? name ?? href ?? kind ?? given.at(-1)]);
  }
  const seen = new Map();
  return found.map(([kind, name]) => {
    const key = `${file}: ${kind} ${short(name)}`;
    seen.set(key, (seen.get(key) ?? 0) + 1);
    return seen.get(key) > 1 ? `${key} (${seen.get(key)})` : key;
  });
}

/** The ones in the frame around the pages, which is written as HTML. */
const controlsInHtml = (text) => [...text.matchAll(/<(a|button|input|select|summary)\s([^>]*)>/g)].map(([, tag, rest]) => `index.html: ${tag} ${rest.match(/(?:id|class)="([^"]*)"/)?.[1] ?? rest}`);

/** Everything there is. A page is a path, a view “show=anki”, a call “GET /today”. */
export function inTheCode() {
  const scripts = readdirSync(`${root}src/web`).filter((name) => name.endsWith(".js")).sort();
  const web = read("src/web.rs"), app = read("src/web/app.js"), charts = read("src/web/charts.js");
  const list = (text, name) => [...text.match(new RegExp(`const ${name}[^=]*=\\s*&?\\[([\\s\\S]*?)\\];`))[1].matchAll(/\["(\w+)"|"(\/[\w-]*)"/g)].map((match) => match[1] ?? match[2]);
  const pages = [...new Set([...list(web, "PAGES"), ...[...app.matchAll(/path: "([^"]+)"/g)].map((match) => match[1])])];
  const api = read("src/api/mod.rs");
  const calls = [...api.matchAll(/\.route\("([^"]+)",/g)].flatMap(({ 1: path, index }) => {
    const [, handlers] = parts(api, index + 6);
    return [...handlers.matchAll(/(?:^|\.)(get|post|put|patch|delete)\(/g)].map((match) => `${match[1].toUpperCase()} ${path}`);
  });
  const tools = [...read("src/mcp/list.rs").matchAll(/^ {4}(?:reads|adds|changes)\("(\w+)"/gm)].map((match) => match[1]);
  const controls = [...controlsInHtml(read("src/web/index.html")), ...scripts.flatMap((name) => controlsIn(name.replace(".js", ""), read(`src/web/${name}`)))];
  const found = { pages, views: [...list(charts, "VIEWS").map((name) => `show=${name}`), ...list(charts, "RANGES").map((name) => `range=${name}`)], controls, calls, tools };
  for (const [name, some] of Object.entries(found)) if (some.length < 5) throw Error(`Only ${some.length} ${name} found in the code. Look at scripts/bench-code.mjs`);
  return found;
}

/** The line a place in one of Michi's scripts is on, for what the browser says was slow. */
export function lineOf(name, position) {
  try {
    return read(`src/web/${name}`).slice(0, position).split("\n").length;
  } catch {
    return null;
  }
}
