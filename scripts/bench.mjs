// How long everything in Michi takes: each page, each button, each call of the API and each
// tool for bots.
//
//     node scripts/bench.mjs                      the made-up log, about two hours
//     node scripts/bench.mjs --runs 1 --at pc     a quick look
//     node scripts/bench.mjs --only shelf         what has “shelf” in its name
//     node scripts/bench.mjs --log big            the made-up log with eight more years
//     node scripts/bench.mjs --log copy.db        a copy of a real log. It is only read
//     node scripts/bench.mjs --program new --against old    two builds of the demo in turn
//     node scripts/bench.mjs --list               what is timed and what isn't, without timing
//     node scripts/bench.mjs --compare a.json b.json        two results next to each other
//     node scripts/bench.mjs --compare a.json               the two builds of one result
//     node scripts/bench.mjs --check              times nothing: presses everything that saves twice, and
//                                                 once while the server is away, by mouse, finger and keys
//
// Two results that were made an hour apart can differ by a quarter with the same build, if
// the computer does other work as well. So a change is only judged by two builds in turn.
//
// Needs Node 22.5 or later and Chromium (CHROME names it, if it isn't found), and builds the
// demo with Cargo unless --program names one. With Caddy on the PATH, or named by CADDY, the
// pages come through it, compressed and over HTTP/2, as docs/DEPLOY.md has it. The result
// says whether they did.
//
// It works on copies in a folder for temporary files, on ports of its own. No other site is
// asked: the demo answers in their place.
//
// Three places to look from: `pc` is a PC next to the server, `far` the same PC with 60 ms to
// the server and 10 Mbit/s, and `phone` a phone on that connection, with a processor four
// times slower. bench-list.mjs has what is timed. A page or button that is new in the code
// and isn't there ends this with an error, before anything is timed.

import { execFileSync, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { cpus, loadavg, tmpdir } from "node:os";
import { join } from "node:path";
import { connect } from "node:tls";
import { parseArgs } from "node:util";
import { gzipSync } from "node:zlib";
import { inTheCode, lineOf } from "./bench-code.mjs";
import { LEFT_OUT, PAGES, PRESSES, READS, once, tools, writes } from "./bench-list.mjs";
import { browser, wait } from "./browser.mjs";

const root = new URL("..", import.meta.url).pathname;
const { values: options, positionals } = parseArgs({
  allowPositionals: true,
  options: {
    log: { type: "string", default: "demo" }, at: { type: "string", default: "pc,far,phone" }, runs: { type: "string", default: "7" },
    only: { type: "string" }, part: { type: "string", default: "api,tools,pages,presses" }, out: { type: "string", default: "target/bench.json" },
    program: { type: "string" }, against: { type: "string" }, list: { type: "boolean" }, check: { type: "boolean" }, compare: { type: "boolean" },
  },
});

const PLACES = {
  pc: { width: 1440, height: 900 },
  far: { width: 1440, height: 900, latency: 60, bytes: 1250000 },
  phone: { width: 390, height: 844, latency: 60, bytes: 1250000, slower: 4 },
};

/* ---------- The list ---------- */

/** What is in the code, each with what times it or why nothing does. */
function everything() {
  const code = inTheCode();
  const timed = new Map();
  const by = (key, name) => timed.set(key, [...new Set([...(timed.get(key) ?? []), name])]);
  for (const page of PAGES) for (const key of page.of ?? []) by(key, page.name);
  for (const press of PRESSES) for (const key of press.of) by(key, press.name);
  for (const [key] of READS) by(key, "itself");
  for (const [, key] of `${writes}${once}`.matchAll(/call\("([A-Z]+ [^"]+)"/g)) by(key, "itself");
  for (const [, key] of `${tools}`.matchAll(/tool\("(\w+)"/g)) by(`tool ${key}`, "itself");
  const all = Object.entries(code).flatMap(([kind, keys]) => keys.map((key) => ({ kind, key: kind === "tools" ? `tool ${key}` : key })));
  for (const one of all) Object.assign(one, { timed: timed.get(one.key), why: LEFT_OUT[one.key] });
  const known = new Set(all.map(({ key }) => key));
  const names = PRESSES.map(({ name }) => name);
  const problems = [
    ...all.filter((one) => !one.timed && !one.why).map(({ key }) => `Nothing times “${key}”. Add it to scripts/bench-list.mjs, or say there why not.`),
    ...[...timed.keys(), ...Object.keys(LEFT_OUT)].filter((key) => !known.has(key)).map((key) => `“${key}” in scripts/bench-list.mjs isn't in the code any more.`),
    ...names.filter((name, i) => names.indexOf(name) !== i).map((name) => `Two are called “${name}”.`),
  ];
  return { all, problems };
}

/* ---------- Numbers ---------- */

const middle = (list) => {
  const sorted = list.filter((n) => n !== null && n !== undefined).toSorted((a, b) => a - b);
  return sorted.length ? (sorted[(sorted.length - 1) >> 1] + sorted[sorted.length >> 1]) / 2 : null;
};
const most = (list) => {
  const some = list.filter((n) => n !== null && n !== undefined);
  return some.length ? Math.max(...some) : null;
};
const ms = (n) => (n === null || n === undefined ? "–" : n < 10 ? n.toFixed(1) : String(Math.round(n)));
const kb = (n) => (n < 1000 ? `${Math.round(n)} B` : `${(n / 1000).toFixed(n < 10000 ? 1 : 0)} kB`);
/** How far the middle half of the runs lies apart, for a measure that one slow run can't move. */
const spread = (list) => {
  const sorted = list.toSorted((a, b) => a - b);
  return sorted[Math.floor((sorted.length - 1) * 0.75)] - sorted[Math.floor((sorted.length - 1) * 0.25)];
};
const main = (one) => (one.kind === "page" || one.leads ? "drawn" : one.kind === "press" ? "done" : "time");
/** What is compared: when it is there, and in the browser also the first answer to a press
 * and the longest time in which the page did nothing else. */
const measures = (one) => (one.kind === "page" ? [["drawn"], ["longest", "longest task"]] : one.kind === "press" ? [[main(one)], ["first", "first answer"], ["longest", "longest task"]] : [["time"]]);
const idOf = (one) => [one.kind, one.place, one.name, one.way].filter(Boolean).join(" | ");

function compare(a, b) {
  const rows = [];
  for (const one of a) {
    const other = b.find((other) => idOf(other) === idOf(one));
    if (!other) continue;
    for (const [key, name] of measures(one)) {
      const [was, is] = [one, other].map((each) => each.runs.map((run) => run[key]).filter((n) => n !== null));
      if (!was.length || !is.length) continue;
      const [before, after] = [middle(was), middle(is)];
      // The same build twice, in turn, was rarely more than 8% apart, and its longest tasks 25%.
      const noise = Math.max(spread(was), spread(is), 2, before * (key === "longest" ? 0.25 : 0.08));
      rows.push({ id: [idOf(one), name].filter(Boolean).join(" | "), before, after, noise, says: Math.abs(after - before) <= noise ? "" : after < before ? "faster" : "slower" });
    }
  }
  if (!rows.length) throw Error("These two have nothing in common");
  for (const { id, before, after, noise, says } of rows) console.log([id, `${ms(before)} → ${ms(after)} ms`, `noise ${ms(noise)}`, says].filter(Boolean).join(" | "));
  const apart = rows.filter((row) => row.before > 0).map((row) => (row.after / row.before - 1) * 100);
  const near = (limit) => Math.round((rows.filter((row) => Math.abs(row.after - row.before) <= Math.max(10, row.before * limit)).length / rows.length) * 100);
  console.log(`\n${rows.length} compared: ${rows.filter((row) => row.says === "faster").length} faster and ${rows.filter((row) => row.says === "slower").length} slower beyond their noise.`);
  console.log(`In the middle ${middle(apart).toFixed(1)}% apart. ${near(0.1)}% of them are within 10% or 10 ms, and ${near(0.2)}% within 20%.`);
}

/* ---------- The server ---------- */

const folder = mkdtempSync(join(tmpdir(), "michi-bench-"));
// Chromium's profile goes there too, so nothing is left if this is stopped half way.
process.env.TMPDIR = folder;
const running = new Set();
process.on("exit", () => {
  for (const program of running) program.kill("SIGKILL");
  rmSync(folder, { recursive: true, force: true, maxRetries: 5 });
});
for (const sign of ["SIGINT", "SIGTERM"]) process.on(sign, () => process.exit(1));

function start(program, args, env = {}) {
  const child = spawn(program, args, { stdio: ["ignore", "pipe", "pipe"], env: { ...process.env, ...env } });
  running.add(child);
  child.text = "";
  for (const stream of ["stdout", "stderr"]) child[stream].on("data", (part) => (child.text = (child.text + part).slice(-20000)));
  child.gone = new Promise((done) => child.on("exit", () => (running.delete(child), done())));
  return child;
}
async function until(test, what) {
  for (let i = 0; i < 1500; i++) {
    const found = await test();
    if (found) return found;
    await wait(20);
  }
  throw Error(`Waited 30 seconds for ${what}`);
}
const freePort = () => new Promise((done) => {
  const server = createServer().listen(0, "127.0.0.1", () => {
    const { port } = server.address();
    server.close(() => done(port));
  });
});

/** What the server has used at most, and what it has now, in MB. */
function memoryOf(pid) {
  try {
    const status = readFileSync(`/proc/${pid}/status`, "utf8");
    return Object.fromEntries([["most", "VmHWM"], ["now", "VmRSS"]].map(([name, key]) => [name, Math.round(status.match(new RegExp(`${key}:\\s+(\\d+)`))[1] / 1000)]));
  } catch {
    return null;
  }
}

const caddy = process.env.CADDY ?? (process.env.PATH ?? "").split(":").map((place) => join(place, "caddy")).find(existsSync);

/** A Michi with a copy of a log, always at the same address. */
async function serve(name, program, args) {
  const [port, front] = [await freePort(), caddy && (await freePort())];
  const tokens = join(folder, name);
  mkdirSync(tokens);
  // The demo works on a copy of the log, and leaves it behind when it is stopped.
  const copies = join(tokens, "copies");
  const site = { name, address: `http://localhost:${port}`, url: caddy ? `https://localhost:${front}` : `http://localhost:${port}`, memory: 0 };
  site.start = async () => {
    mkdirSync(copies);
    site.program = start(program, ["--port", String(port), "--tokens", tokens, ...args], { TMPDIR: copies });
    let ended = false;
    site.program.gone.then(() => (ended = true));
    await until(() => {
      if (ended) throw Error(`The demo ended: ${site.program.text}`);
      return site.program.text.includes("http://");
    }, "the demo");
    site.token = readFileSync(join(tokens, "change.token"), "utf8").trim();
  };
  site.stop = async () => {
    site.memory = Math.max(site.memory, memoryOf(site.program.pid)?.most ?? 0);
    site.program.kill();
    await site.program.gone;
    rmSync(copies, { recursive: true, force: true });
  };
  site.again = async () => {
    await site.stop();
    await site.start();
  };
  site.api = async (method, path, body) => {
    const response = await fetch(`${site.address}/api/v1${path}`, { method, body: body && JSON.stringify(body), headers: { ...(body && { "Content-Type": "application/json" }), Connection: "close" } });
    const text = await response.text();
    if (!response.ok) throw Error(`${method} ${path.replace(/[0-9a-f]{16,}/g, "…")} answers ${response.status}: ${text}`);
    return JSON.parse(text);
  };
  await site.start();
  if (!caddy) return site;
  const file = join(tokens, "Caddyfile");
  writeFileSync(file, `{\n\tadmin off\n\tskip_install_trust\n\tauto_https disable_redirects\n\tstorage file_system ${tokens}/caddy\n\tservers {\n\t\tprotocols h1 h2\n\t}\n}\n
https://localhost:${front} {\n\tbind 127.0.0.1\n\ttls internal\n\tencode zstd gzip\n\treverse_proxy 127.0.0.1:${port}\n}\n`);
  site.front = start(caddy, ["run", "--config", file, "--adapter", "caddyfile"], { HOME: tokens, XDG_DATA_HOME: tokens, XDG_CONFIG_HOME: tokens });
  // Chromium keeps nothing from a site whose certificate it doesn't know, so it is told this one.
  site.key = await until(() => new Promise((done) => {
    const socket = connect({ host: "127.0.0.1", port: front, servername: "localhost", rejectUnauthorized: false }, () => {
      done(createHash("sha256").update(socket.getPeerX509Certificate().publicKey.export({ type: "spki", format: "der" })).digest("base64"));
      socket.destroy();
    }).on("error", () => done(null));
  }), "Caddy");
  return site;
}

/** What the paths and presses in bench-list.mjs need to know of a log. */
async function learn(site) {
  const day = (at, n) => new Date(Date.parse(`${at}T12:00:00Z`) + n * 86400000).toISOString().slice(0, 10);
  const [today, { titles }, { activities }, lines, { decks }, { note_types: noteTypes }, { devices }] = await Promise.all(["/today", "/titles", "/activities", "/lines", "/anki/decks", "/anki/note-types", "/devices"].map((path) => site.api("GET", path)));
  const ago = (n) => day(today.day, -n);
  // The one they have read most of what still goes on, and one that has no goal. What is
  // watched or listened to has no length, so not every button is there.
  const heard = activities.filter((one) => ["watching", "listening"].includes(one.builtin)).map((one) => one.id);
  const works = titles.filter((title) => !title.general);
  const going = works.filter((title) => !["finished", "dropped"].includes(title.status) && title.characters > 0 && !heard.includes(title.activity_id)).sort((a, b) => b.seconds - a.seconds);
  const title = going[0] ?? works[0];
  const { plans } = await site.api("GET", "/goals");
  const other = works.find((one) => one !== title && !plans.some((plan) => plan.title_id === one.id));
  let shown = ago(1);
  for (let n = 1; n < 60; n++) {
    if ((await site.api("GET", `/days/${ago(n)}`)).entries.length < 2) continue;
    shown = ago(n);
    break;
  }
  const words = lines.lines && (await site.api("GET", `/stats/words?by=day&from=${ago(30)}&to=${today.day}`)).to_learn;
  return {
    today: today.day, first: today.first_day, ago, week: ago(13), later: ago(-120), month: ago(62).slice(0, 7), day: shown,
    title: title.id, other: other.id, cover: titles.find((one) => one.cover)?.cover.medium, lines: lines.lines, word: words && words.find((word) => word.lines)?.id,
    activity: activities.find((one) => !one.archived && one.builtin === "listening")?.id ?? activities.at(-1).id,
    deck: decks[0]?.id, noteType: noteTypes[0], device: devices.find((one) => !one.revoked_at)?.id,
  };
}

/* ---------- Files to upload ---------- */

/** The database of GameSentenceMiner, with 2,000 made-up lines, and a cover. */
async function files() {
  const { DatabaseSync } = await import("node:sqlite");
  const gsm = join(folder, "gsm.db");
  const data = new DatabaseSync(gsm);
  data.exec(readFileSync(`${root}tests/apps_data/gsm.sql`, "utf8"));
  const put = data.prepare("INSERT INTO game_lines (id, game_name, line_text, timestamp, game_id) VALUES (?, ?, ?, ?, ?)");
  data.exec("BEGIN");
  for (let i = 0; i < 2000; i++) put.run(`bench-${i}`, "zz", "とても静かな夏の海。青い海を散歩する。", 1764000000 + Math.floor(i / 100) * 86400 + (i % 100) * 20, "bench");
  data.exec("COMMIT");
  data.close();
  return { gsm, cover: `${root}examples/covers/island.jpg` };
}

/* ---------- Without a browser ---------- */

async function timeCall(site, method, path, body) {
  const upload = body instanceof FormData;
  const began = performance.now();
  const response = await fetch(`${site.address}${path.startsWith("/covers") || path.startsWith("/api") ? "" : "/api/v1"}${path}`, {
    method, body: body && !upload ? JSON.stringify(body) : body, headers: body && !upload ? { "Content-Type": "application/json" } : {},
  });
  const bytes = Buffer.from(await response.arrayBuffer());
  const time = performance.now() - began;
  if (!response.ok) throw Error(`${method} answers ${response.status}: ${bytes.toString().slice(0, 300)}`);
  const json = response.headers.get("content-type")?.includes("json");
  return { answer: json ? JSON.parse(bytes) : null, run: { time: Math.round(time * 100) / 100, bytes: bytes.length, packed: json ? gzipSync(bytes).length : bytes.length } };
}

async function api(sites, log, given, runs, keep) {
  for (const [name, path, what] of READS) {
    if (!wanted(name)) continue;
    const at = path(log);
    if (!at) {
      keep.skip({ kind: "call", name }, "this log has nothing for it");
      continue;
    }
    for (let i = -2; i < runs; i++) for (const site of sites) {
      const { run } = await timeCall(site, "GET", at);
      if (i >= 0) keep(site, { kind: "call", name, way: what }, run);
    }
  }
  const form = (path) => {
    const body = new FormData();
    body.append("file", new Blob([readFileSync(path)]), path.split("/").at(-1));
    return body;
  };
  const body = { cover: () => form(given.cover), gsm: () => form(given.gsm) };
  const caller = (site, count) => async (name, path, body) => {
    const { answer, run } = await timeCall(site, name.split(" ")[0], path, body);
    if (count && wanted(name)) keep(site, { kind: "call", name }, run);
    return answer;
  };
  if (options.only && ![...`${writes}${once}`.matchAll(/call\("([^"]+)"/g)].some(([, name]) => wanted(name))) return;
  for (let i = -1; i < runs; i++) for (const site of sites) await writes(caller(site, i >= 0), log, { cover: body.cover() });
  for (let i = 0; i < runs; i++) for (const site of sites) {
    await site.again();
    await once(caller(site, true), log, { gsm: body.gsm });
  }
  for (const site of sites) await site.again();
}

async function allTools(sites, log, runs, keep) {
  if (options.only && ![...`${tools}`.matchAll(/tool\("(\w+)"/g)].some(([, name]) => wanted(`tool ${name}`))) return;
  for (let i = -1; i < runs; i++) for (const site of sites) {
    await tools(async (name, given = {}, what) => {
      const began = performance.now();
      const response = await fetch(`${site.address}/mcp`, {
        method: "POST", headers: { "Content-Type": "application/json", Accept: "application/json, text/event-stream", Authorization: `Bearer ${site.token}` },
        body: JSON.stringify({ jsonrpc: "2.0", id: 1, method: "tools/call", params: { name, arguments: given } }),
      });
      const text = await response.text();
      const time = Math.round((performance.now() - began) * 100) / 100;
      const { result } = JSON.parse(text);
      if (!response.ok || !result || result.isError) throw Error(`The tool ${name} answers ${text.slice(0, 300)}`);
      if (i >= 0 && wanted(`tool ${name}`)) keep(site, { kind: "tool", name: `tool ${name}`, way: what }, { time, bytes: text.length, packed: gzipSync(text).length });
      return result.structuredContent;
    }, log);
  }
  for (const site of sites) await site.again();
}

/* ---------- With a browser ---------- */

/** What was to be pressed isn't on the page. */
class Missing extends Error {}

async function chromium(sites) {
  const b = await browser({ options: [...(caddy ? [`--ignore-certificate-errors-spki-list=${sites.map((site) => site.key).join(",")}`] : []), "--disable-background-networking", "--disable-component-update"] });
  await b.cdp("Page.addScriptToEvaluateOnNewDocument", { source: readFileSync(`${root}scripts/bench-page.js`, "utf8") });
  const calm = (drawn = false) => b.js(`window.bench.calm(${drawn})`);
  let place;
  /** Everything up to the press is quick. Only what is timed has the connection of the place. */
  const slow = async (on) => {
    const { latency = 0, bytes = -1, slower = 1 } = on ? place : {};
    await b.cdp("Network.emulateNetworkConditions", { offline: false, latency, downloadThroughput: bytes, uploadThroughput: bytes });
    await b.cdp("Emulation.setCPUThrottlingRate", { rate: slower });
  };

  /** Finds the first one on the page that can be seen, or waits a moment for it. */
  async function find(selector, { named, nth = 0 } = {}) {
    for (let i = 0; i < 40; i++) {
      const found = await b.js(`(() => {
        const all = [...document.querySelectorAll(${JSON.stringify(selector)})].filter((one) => one.checkVisibility() && one.getClientRects().length && !one.disabled${named ? ` && one.closest("li")?.textContent.includes(${JSON.stringify(named)})` : ""});
        window.bench.aim = all.at(${nth});
        window.bench.aim?.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
        return all.length;
      })()`);
      if (found) return found;
      await wait(50);
    }
    throw new Missing(`There is no ${selector}`);
  }
  const boxOf = () => b.js("(() => { const { x, y, width, height } = window.bench.aim.getBoundingClientRect(); return { x, y, width, height }; })()");
  const letter = async (text) => {
    await b.cdp("Input.dispatchKeyEvent", { type: "keyDown", key: text, text, unmodifiedText: text });
    await b.cdp("Input.dispatchKeyEvent", { type: "keyUp", key: text });
  };
  const KEYS = { ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40, Backspace: 8 };
  const key = async (name) => {
    for (const type of ["keyDown", "keyUp"]) await b.cdp("Input.dispatchKeyEvent", { type, key: name, code: name, windowsVirtualKeyCode: KEYS[name] });
  };

  /** Gets ready for a step: `[what to do, the event that it begins with]`. `by` is what a
   * click is made with: the mouse, a finger or the keys. */
  async function ready(step, by = "mouse") {
    if (typeof step === "string") step = { click: step };
    if (step.click) {
      await find(step.click, { named: step.named, nth: step.last ? -1 : 0 });
      await calm();
      if (by === "keys") {
        await b.js("(window.bench.aim.control ?? window.bench.aim).focus()");
        const [name, code, text] = (await b.js("window.bench.aim.localName")) === "label" ? [" ", 32, " "] : ["Enter", 13, "\r"];
        return [async () => {
          await b.cdp("Input.dispatchKeyEvent", { type: "keyDown", key: name, code: name === " " ? "Space" : name, windowsVirtualKeyCode: code, text });
          await b.cdp("Input.dispatchKeyEvent", { type: "keyUp", key: name, code: name === " " ? "Space" : name, windowsVirtualKeyCode: code });
        }, "keydown"];
      }
      const box = await boxOf();
      // A row that is wider than the window is pressed where it can be seen.
      const [x, y] = [Math.min(Math.max(box.x + box.width / 2, 2), place.width - 2), box.y + box.height / 2];
      // A page asks for the next one when the mouse rests on a link. Here it comes and
      // presses at once, like a finger: nothing may begin before the connection is slow.
      if (by === "finger") return [async () => {
        await b.cdp("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x, y }] });
        await b.cdp("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
      }, "click"];
      if (!(await b.js("Boolean(window.bench.aim.closest('a[href]'))"))) await b.mouse("mouseMoved", x, y);
      return [async () => {
        await b.mouse("mousePressed", x, y, 1);
        await b.mouse("mouseReleased", x, y);
      }, "click"];
    }
    if (step.point || step.drag) {
      await find(step.point ?? step.drag);
      await calm();
      const box = await boxOf();
      const y = box.y + box.height / 2;
      const at = (part) => box.x + box.width * part;
      await b.mouse("mouseMoved", at(0.3), y);
      if (step.point) return [() => b.mouse("mouseMoved", at(0.62), y), "pointermove"];
      await b.mouse("mousePressed", at(0.3), y, 1);
      for (const part of [0.4, 0.5, 0.6]) await b.mouse("mouseMoved", at(part), y, 1);
      return [() => b.mouse("mouseReleased", at(0.6), y), "pointerup"];
    }
    if (step.file) {
      await until(() => b.js(`!!document.querySelector(${JSON.stringify(step.on)})`), step.on).catch(() => {
        throw new Missing(`There is no ${step.on}`);
      });
      const { result } = await b.cdp("Runtime.evaluate", { expression: `document.querySelector(${JSON.stringify(step.on)})` });
      return [() => b.cdp("DOM.setFileInputFiles", { files: [step.path], objectId: result.objectId }), "change"];
    }
    await find(step.next ?? step.on);
    await b.js("window.bench.aim.focus({ preventScroll: true })");
    if (step.next) {
      const last = await b.js("window.bench.aim.selectedIndex === window.bench.aim.options.length - 1");
      return [() => key(last ? "ArrowUp" : "ArrowDown"), "keydown"];
    }
    if (step.key) return [() => key(step.key), "keydown"];
    return [async () => {
      for (const one of step.type) await letter(one);
    }, "keydown"];
  }

  async function take(step) {
    if (step.wait) return wait(step.wait);
    if (step.unfold) return b.js(`(() => { const one = document.querySelector(${JSON.stringify(step.unfold)}); if (one) one.open = true; })()`);
    if (step.set || step.clear) {
      await find(step.set ?? step.clear);
      return b.js(`(() => { const one = window.bench.aim; one.value = ${JSON.stringify(step.to ?? "")}; for (const type of ["input", "change"]) one.dispatchEvent(new Event(type, { bubbles: true })); })()`);
    }
    if (step.until) {
      // One after the other, until one has what is looked for.
      const all = await find(step.until);
      for (let i = 0; i < Math.min(step.after ? 20 : all, step.most ?? 20); i++) {
        await take({ click: step.until, nth: step.after ? 0 : i });
        await calm();
        if (await b.js(`!!document.querySelector(${JSON.stringify(step.has)})`)) return;
        await take(step.close);
        await calm();
        if (step.after && (await b.js(`document.querySelector(${JSON.stringify(step.after)}).disabled`))) break;
        if (step.after) await take(step.after);
        await calm();
      }
      throw new Missing(`None has ${step.has}`);
    }
    if (step.nth) {
      await find(step.click, { nth: step.nth });
      await calm();
      const box = await boxOf();
      await b.mouse("mousePressed", box.x + box.width / 2, box.y + box.height / 2, 1);
      return b.mouse("mouseReleased", box.x + box.width / 2, box.y + box.height / 2);
    }
    const [act] = await ready(step);
    await act();
  }

  const go = async (url) => {
    const { errorText } = await b.cdp("Page.navigate", { url });
    if (errorText) throw Error(`The page doesn't open: ${errorText}`);
  };
  /** Opens a page as quickly as it can, to press something on it. */
  async function open(site, path) {
    await slow(false);
    await b.cdp("Storage.clearDataForOrigin", { origin: site.url, storageTypes: "local_storage" });
    await go("about:blank");
    await go(site.url + path);
    await calm(true);
  }
  const arm = ({ from = "null", on, done = "true", leads = false, changes }) => b.js(`(() => {
    const said = () => document.querySelector(${JSON.stringify(changes ?? "#none")})?.textContent;
    const was = said();
    window.bench.arm({ from: ${from}, on: ${JSON.stringify(on)}, fresh: ${leads}, done: () => Boolean(${leads ? "window.bench.isDrawn()" : done})${changes ? " && said() !== was" : ""} });
  })()`);
  const result = () => b.js("window.bench.result()");

  return {
    ...b, calm, slow, open, take, ready, arm, result, go,
    look: async (name, zone) => {
      place = PLACES[name];
      await b.view(place.width, place.height, { still: false });
      await b.cdp("Emulation.setTimezoneOverride", { timezoneId: zone ?? "Europe/London" });
    },
  };
}

/** The first visit, a later one, from another page, and back to it. */
async function onePage(b, site, page, place, log, keep) {
  const path = page.path(log);
  const one = { kind: "page", place, name: page.name };
  // Only whole rounds count.
  const round = [];
  const add = (way, run) => round.push([way, run]);
  const done = page.done ?? "window.bench.isDrawn()";
  const visit = async () => {
    await b.go("about:blank");
    await b.slow(true);
    await b.go(site.url + path);
    if (page.done) await b.js(`window.bench.want(() => Boolean(${done}))`);
    return b.result();
  };
  await b.open(site, path);
  await b.cdp("Network.clearBrowserCache");
  add("first visit", await visit());
  await b.calm();
  await b.slow(false);
  add("later visit", await visit());
  const resolve = (link) => (typeof link === "function" ? link(log) : typeof link === "object" ? link[place] ?? link.pc : link);
  if (page.link) {
    await b.open(site, page.from);
    const [act, on] = await b.ready(resolve(page.link));
    await b.arm({ on, leads: true });
    await b.slow(true);
    await act();
    add("from another page", await b.result());
  }
  if (page.back !== false) {
    await b.open(site, path);
    await b.take(`nav a[href='${path === "/history" ? "/goals" : "/history"}']`);
    await b.calm(true);
    await b.arm({ from: "performance.now()", leads: true });
    await b.slow(true);
    await b.js("window.bench.back()");
    add("back", await b.result());
  }
  await b.slow(false);
  for (const [way, run] of round) keep(site, { ...one, way }, run);
}

/** Opens the page of a press, and gets ready for it. */
async function before(b, site, item, place, log, given, by) {
  const press = item.press[place] !== undefined ? item.press[place] : item.press.pc ?? item.press;
  await b.slow(false);
  if (item.fresh) await site.again();
  if (item.setup) await item.setup(site.api, log);
  await b.open(site, item.at(log));
  for (const step of item.before ?? []) {
    await b.take(step);
    await b.calm();
  }
  const again = () => b.ready(press.file ? { ...press, path: given[press.file] } : press, by);
  const [act, on] = await again();
  await b.calm();
  return { act, on, again };
}

async function onePress(b, site, item, place, log, given) {
  const { act, on } = await before(b, site, item, place, log, given);
  await b.arm({ on, done: item.done, leads: item.leads, changes: item.changes });
  await b.slow(true);
  await act();
  try {
    return await b.result();
  } finally {
    await b.slow(false);
  }
}

/* ---------- Pressed twice, and without a server ---------- */

/** What a page says, and how all that can be set on it is set. */
const STATE = `(() => {
  const set = (one) => [one.id, one.type === "checkbox" || one.type === "radio" ? one.checked : one.type === "file" ? "" : one.value];
  return JSON.stringify([document.querySelector("#main").innerText, [...document.querySelectorAll("#main input, #main select")].map(set), [...document.querySelectorAll("dialog input, dialog select")].map(set)]);
})()`;
/** From now on the page's changes take a moment, or don't arrive. What it reads does. */
const between = (how) => `(() => {
  const ask = window.bench.ask ??= window.fetch;
  window.bench.sent = [];
  window.bench.busy = 0;
  window.fetch = async (path, options = {}) => {
    if (!options.method || options.method === "GET" || /\\/(seen|search|suggestions)$/.test(path)) return ask(path, options);
    window.bench.sent.push(options.method + " " + path);
    window.bench.busy++;
    try {
      await new Promise((done) => setTimeout(done, 300));
      if (${how === "away"}) throw new TypeError("no connection");
      return await ask(path, options);
    } finally {
      window.bench.busy--;
    }
  };
})()`;
const SAID = "[...document.querySelectorAll('#dialog-error, #note .note')].map((one) => one.textContent).join(' ')";

/** Problems with one thing that saves. */
async function onCheck(b, site, item, place, log, given, by) {
  const problems = [];
  const check = (good, what) => good || problems.push(what);
  const press = item.press[place] ?? item.press.pc ?? item.press;
  // Each press on a switch or a list is another choice.
  const chooses = press.next || press.click?.startsWith("label") || String(press).startsWith("label");

  let { act, on, again } = await before(b, site, item, place, log, given, by);
  if (!press.file) {
    await b.js(between("slow"));
    await b.arm({ on, done: item.done, leads: item.leads, changes: chooses ? undefined : item.changes });
    await act();
    await act();
    if (chooses) await until(() => b.js("window.bench.sent.length > 1"), "the second choice").catch(() => {});
    await until(() => b.js("!window.bench.busy"), "the answer");
    await b.result();
    const sent = await b.js("window.bench.sent");
    if (chooses) {
      check(sent.length === 2, `sent ${sent.length} choices of 2`);
      const now = await b.js(STATE);
      await b.open(site, item.at(log));
      for (const step of item.before ?? []) await b.take(step);
      await b.calm();
      check(now === (await b.js(STATE)), "shows another choice than the last one that was saved");
    } else check(sent.length === 1, `sent ${sent.length ? sent.join(", ") : "nothing"}`);
    check(!(await b.js("document.querySelectorAll('[aria-busy]').length")), "is still at work");
    ({ act, again } = await before(b, site, item, place, log, given, by));
  }

  const was = await b.js(STATE);
  await b.js(between("away"));
  await act();
  await until(() => b.js(`${SAID}.includes("Michi isn’t answering")`), "a word that it wasn't saved").catch(({ message }) => problems.push(message));
  await b.calm();
  const [main, set, asked] = JSON.parse(was);
  const [mainNow, setNow, askedNow] = JSON.parse(await b.js(STATE));
  // A timer goes on.
  check(item.name.includes("Stop Timer") || main === mainNow, "the page changed, though nothing was saved");
  check(JSON.stringify(set) === JSON.stringify(setNow), `a control shows what wasn't saved: ${JSON.stringify(setNow.filter((one, i) => String(one) !== String(set[i])))}`);
  if (askedNow.length) check(JSON.stringify(asked) === JSON.stringify(askedNow), "the dialog lost what was typed");
  check(!(await b.js("document.querySelectorAll('[aria-busy]').length")), "is still at work after it failed");
  // Then it works, unless the button went with its dialog.
  await b.js("window.fetch = window.bench.ask");
  if (asked.length && !askedNow.length) return problems;
  try {
    const [once, on] = await again();
    await b.arm({ on, done: item.done, leads: item.leads, changes: item.changes });
    await once();
    await b.result();
  } catch (problem) {
    problems.push(`doesn't work after it failed: ${problem.message.split("\n")[0]}`);
  }
  return problems;
}

/* ---------- All of it ---------- */

const wanted = (name) => !options.only || name.toLowerCase().includes(options.only.toLowerCase());

/** One line for what was timed. */
function told(one) {
  const all = (key) => one.runs.map((run) => run[key]);
  const name = [one.site !== "new" && one.site, one.place, one.name, one.way].filter(Boolean).join(" | ");
  const parts = one.kind === "page" ? [`drawn ${ms(middle(all("drawn")))} ms (slowest ${ms(most(all("drawn")))})`, `at rest ${ms(middle(all("done")))}`, `${kb(middle(all("bytes")))} in ${middle(all("requests"))}`]
    : one.kind === "press" ? [`first ${ms(middle(all("first")))} ms`, `done ${ms(middle(all(main(one))))} (slowest ${ms(most(all(main(one))))})`]
      : [`${ms(middle(all("time")))} ms (slowest ${ms(most(all("time")))})`, `${kb(middle(all("bytes")))}, ${kb(middle(all("packed")))} packed`];
  const longest = middle(all("longest"));
  return `${name}: ${parts.join(", ")}${longest ? `, longest task ${ms(longest)}` : ""}`;
}

function build() {
  console.log("Building the demo");
  execFileSync("cargo", ["build", "--release", "--locked", "--example", "demo"], { cwd: root, stdio: "inherit" });
  return join(process.env.CARGO_TARGET_DIR ?? `${root}target`, "release/examples/demo");
}

async function run() {
  if (options.compare) {
    const [first, second] = positionals.map((path) => JSON.parse(readFileSync(path, "utf8")).results);
    return second ? compare(first, second) : compare(...["old", "new"].map((name) => first.filter((one) => one.site === name)));
  }
  const { all, problems } = everything();
  if (options.list) for (const { kind, key, timed, why } of all) console.log(`${kind} | ${key} | ${timed?.join("; ") ?? `not timed: it ${why}`}`);
  if (problems.length) {
    console.error(problems.join("\n"));
    process.exitCode = 1;
    return;
  }
  console.log(`${all.length} things in the code: ${all.filter((one) => one.timed).length} are timed, and ${all.filter((one) => !one.timed).length} have a reason why not.`);
  if (options.list) return;

  const program = options.program ?? build();
  const log = join(folder, "log.db");
  const made = { demo: [], big: ["--years", "8"] }[options.log];
  if (made) execFileSync(program, ["--save", log, ...made], { stdio: "inherit" });
  else copyFileSync(options.log, log);
  const args = ["--db", log, ...(made ? ["--friday"] : [])];
  const sites = [await serve("new", program, args), ...(options.against ? [await serve("old", options.against, args)] : [])];
  const known = await learn(sites[0]);
  const given = await files();
  const runs = Number(options.runs);
  const parts = options.part.split(",");
  const places = options.at.split(",");

  const report = {
    began: new Date().toISOString(), log: made ? options.log : "a copy", runs, processors: cpus().length, processor: cpus()[0]?.model, front: caddy ? "Caddy, HTTP/2, zstd and gzip" : "none, HTTP/1.1, not compressed",
    commit: execFileSync("git", ["-C", root, "rev-parse", "--short", "HEAD"], { encoding: "utf8" }).trim(), results: [], missing: [], failed: [],
  };
  const save = () => {
    report.ended = new Date().toISOString();
    report.memory = Object.fromEntries(sites.map((site) => [site.name, Math.max(site.memory, memoryOf(site.program.pid)?.most ?? 0)]));
    mkdirSync(join(root, "target"), { recursive: true });
    writeFileSync(options.out.startsWith("target/") ? root + options.out : options.out, JSON.stringify(report));
  };
  const end = () => {
    save();
    for (const [name, most] of Object.entries(report.memory)) console.log(`The server ${name === "new" ? "" : `(${name}) `}used at most ${most} MB.`);
    if (sites.length > 1) {
      console.log("\nThe old build → the new one:");
      compare(...["old", "new"].map((name) => report.results.filter((one) => one.site === name)));
    }
    if (report.failed.length) {
      console.log(`${report.failed.length} couldn't be timed.`);
      process.exitCode = 1;
    }
  };
  const keep = (site, what, run) => {
    let one = report.results.find((one) => one.site === site.name && idOf(one) === idOf(what));
    if (!one) report.results.push((one = { site: site.name, ...what, runs: [] }));
    one.runs.push({ ...run, load: Math.round(loadavg()[0] * 10) / 10 });
  };
  keep.skip = (what, why) => {
    report.missing.push({ ...what, why });
    console.log(`${idOf(what)}: not in this log, ${why}`);
  };
  const say = (from) => {
    for (const one of report.results.slice(from)) console.log(told(one));
    save();
  };

  if (parts.includes("api") && !options.check) {
    await api(sites, known, given, runs, keep);
    say(0);
  }
  if (parts.includes("tools") && !options.check) {
    const from = report.results.length;
    await allTools(sites, known, runs, keep);
    say(from);
  }
  if (!parts.includes("pages") && !parts.includes("presses")) return end();

  const b = await chromium(sites);
  /** Runs one of them so often, for each build in turn. One mistake is forgiven, since Chromium makes some too. */
  const each = async (what, act, may) => {
    const from = report.results.length;
    let mistakes = 0;
    for (let i = 0; i < runs; i++) for (const site of sites) {
      try {
        await act(site);
      } catch (problem) {
        await b.slow(false);
        if (problem instanceof Missing && may) return keep.skip(what, may);
        if (++mistakes < 2) {
          i--;
          break;
        }
        report.failed.push({ ...what, problem: problem.message.split("\n")[0] });
        console.log(`${idOf(what)}: FAILED, ${problem.message.split("\n")[0]}`);
        return say(from);
      }
    }
    say(from);
  };

  if (options.check) {
    let checked = 0, wrong = 0;
    for (const place of places) for (const by of place === "phone" ? ["finger"] : ["mouse", "keys"]) {
      await b.look(place);
      for (const item of PRESSES.filter((item) => item.name.startsWith("Save: ") && wanted(item.name) && !item.empty && !(item.only === "wide" && place === "phone"))) {
        // A file and a list are chosen in the same way with each of them.
        if (by === "keys" && (item.press.file || item.press.next)) continue;
        // This one opens a dialog.
        if (item.done === "document.querySelector('dialog[open]')") continue;
        const problems = await onCheck(b, sites[0], item, place, known, given, by).catch((problem) => (problem instanceof Missing && item.may ? null : [problem.message.split("\n")[0]]));
        if (!problems) continue;
        checked++;
        if (problems.length) wrong++;
        console.log(`${place}, ${by} | ${item.name}: ${problems.length ? `FAIL, ${problems.join("; ")}` : "fine"}`);
      }
    }
    await b.close();
    console.log(`${checked} checked, ${wrong} with problems.`);
    process.exitCode = wrong ? 1 : 0;
    return;
  }

  for (const place of places) {
    await b.look(place);
    if (parts.includes("pages")) for (const page of PAGES.filter((page) => wanted(page.name))) {
      await each({ kind: "page", place, name: page.name }, (site) => onePage(b, site, page, place, known, keep));
    }
    if (!parts.includes("presses")) continue;
    for (const item of PRESSES.filter((item) => wanted(item.name) && !item.empty)) {
      if (item.only === "phone" ? place !== "phone" : item.only === "wide" && place === "phone") continue;
      if (item.zone) await b.look(place, item.zone);
      const what = { kind: "press", place, name: item.name, saves: item.saves, leads: item.leads };
      await each(what, async (site) => keep(site, what, await onePress(b, site, item, place, known, given)), item.may);
      // The next ones begin with the log as it was.
      if (item.fresh) for (const site of sites) await site.again();
      if (item.zone) await b.look(place);
    }
  }

  const empty = PRESSES.filter((item) => item.empty && wanted(item.name));
  if (parts.includes("presses") && empty.length) {
    const none = await serve("empty", program, ["--empty"]);
    if (none.key) {
      await b.close();
      Object.assign(b, await chromium([none]));
    }
    const bare = { today: known.today };
    for (const place of places) {
      await b.look(place);
      for (const item of empty) {
        const what = { kind: "press", place, name: item.name, leads: item.leads };
        const from = report.results.length;
        for (let i = 0; i < runs; i++) keep(sites[0], what, await onePress(b, none, item, place, bare, given));
        say(from);
      }
    }
  }
  report.logged = [...new Set(b.logs)].slice(0, 20);
  await b.close();
  end();
}

run().then(() => process.exit(process.exitCode), (problem) => {
  console.error(problem);
  process.exit(1);
});
