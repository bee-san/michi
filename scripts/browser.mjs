// A headless Chromium and a demo server, for ui-check.mjs, pictures.mjs and covers.mjs. Needs Node 22 or
// later and nothing else. CHROME names the browser, if it isn't found.

import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

export const wait = (ms) => new Promise((done) => setTimeout(done, ms));
const root = new URL("..", import.meta.url).pathname;

/** Ends a program with this script, also if the script stops on an error. That comes first at
 * the end and at once, or the program writes to a folder that is being deleted. */
const endWithUs = (program) => process.prependListener("exit", () => program.kill("SIGKILL"));

/** The first line a program writes that fits, or an error if it ends first. */
function line(program, stream, pattern) {
  return new Promise((found, failed) => {
    let text = "";
    program[stream].on("data", (part) => {
      text += part;
      const match = text.match(pattern);
      if (match) found(match[0]);
    });
    program.on("exit", (code) => failed(Error(`${program.spawnfile} ended with ${code}: ${text}`)));
    program.on("error", failed);
  });
}

/** Starts the demo on a free port. It has to be built already. */
export async function demo(...options) {
  const program = join(root, "target/debug/examples/demo");
  if (!existsSync(program)) throw Error("Build the demo first: cargo build --example demo");
  // It works on a log in a folder for temporary files, and leaves it there when it is stopped.
  const folder = mkdtempSync(join(tmpdir(), "michi-demo-"));
  const clear = () => rmSync(folder, { recursive: true, force: true });
  const server = spawn(program, ["--port", "0", ...options], { stdio: ["ignore", "pipe", "inherit"], env: { ...process.env, TMPDIR: folder } });
  endWithUs(server);
  server.on("exit", clear);
  process.on("exit", clear);
  const url = await line(server, "stdout", /http:\/\/\S+/);
  return { url: url.replace("127.0.0.1", "localhost"), stop: () => server.kill() };
}

function findChrome() {
  const known = [process.env.CHROME, "/usr/bin/chromium", "/usr/bin/chromium-browser", "/usr/bin/google-chrome", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"];
  const found = known.find((path) => path && existsSync(path));
  if (!found) throw Error("No Chromium found. Set CHROME to its path.");
  return found;
}

/** With `at`, every name leads to that address, whatever DNS says. `options` are more of
 * Chromium's own. */
export async function browser({ at, options = [] } = {}) {
  const profile = mkdtempSync(join(tmpdir(), "michi-ui-"));
  const chrome = spawn(findChrome(), ["--headless=new", "--no-sandbox", "--disable-gpu", "--disable-dev-shm-usage", "--remote-debugging-port=0", `--user-data-dir=${profile}`, ...(at ? [`--host-resolver-rules=MAP * ${at}`] : []), ...options, "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
  endWithUs(chrome);
  const { port } = new URL(await line(chrome, "stderr", /ws:\/\/\S+/));
  const page = (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).find((target) => target.type === "page");
  const socket = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((open) => (socket.onopen = open));

  let id = 0;
  const waiting = new Map();
  /** Errors, warnings and refused requests that the page caused. */
  const logs = [];
  /** Requests that readOnly() didn't let out. */
  const stopped = [];
  socket.onmessage = ({ data }) => {
    const { id, result, error, method, params } = JSON.parse(data);
    if (id) {
      const [done, failed] = waiting.get(id);
      error ? failed(Error(error.message)) : done(result);
    } else if (method === "Fetch.requestPaused") {
      const { requestId, request } = params;
      const reads = ["GET", "HEAD"].includes(request.method);
      if (!reads) stopped.push(`${request.method} ${request.url}`);
      // A page that is left meanwhile takes its requests with it.
      cdp(...(reads ? ["Fetch.continueRequest", { requestId }] : ["Fetch.failRequest", { requestId, errorReason: "BlockedByClient" }])).catch(() => {});
    } else if (method === "Runtime.exceptionThrown") logs.push(params.exceptionDetails.exception?.description ?? params.exceptionDetails.text);
    else if (method === "Runtime.consoleAPICalled" && ["error", "warning"].includes(params.type)) logs.push(params.args.map((arg) => arg.value ?? arg.description).join(" "));
    else if (method === "Log.entryAdded" && ["error", "warning"].includes(params.entry.level)) logs.push(`${params.entry.text} ${params.entry.url ?? ""}`);
  };
  const cdp = (method, params = {}) => new Promise((done, failed) => {
    waiting.set(++id, [done, failed]);
    socket.send(JSON.stringify({ id, method, params }));
  });
  for (const domain of ["Page", "Runtime", "Log", "Network"]) await cdp(`${domain}.enable`);
  await cdp("Emulation.setFocusEmulationEnabled", { enabled: true });

  const js = async (expression) => {
    const { result, exceptionDetails } = await cdp("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true, userGesture: true });
    if (exceptionDetails) throw Error(`${exceptionDetails.exception?.description ?? exceptionDetails.text}\nin ${expression.slice(0, 200)}`);
    return result.value;
  };
  const until = async (expression, what = expression) => {
    for (let i = 0; i < 100; i++) {
      if (await js(expression)) return;
      await wait(50);
    }
    throw Error(`Waited 5 seconds for: ${what}`);
  };
  const keys = { Tab: 9, Enter: 13, Escape: 27, End: 35, Home: 36, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40 };
  const press = async (key, modifiers = 0) => {
    const event = { key, code: key, modifiers, windowsVirtualKeyCode: keys[key], text: key === "Enter" ? "\r" : undefined };
    await cdp("Input.dispatchKeyEvent", { type: "keyDown", ...event });
    await cdp("Input.dispatchKeyEvent", { type: "keyUp", ...event });
    await wait(30);
  };
  const mouse = (type, x, y, buttons = 0) => cdp("Input.dispatchMouseEvent", { type, x, y, button: type === "mouseMoved" && !buttons ? "none" : "left", buttons, clickCount: 1 });
  let wide;
  return {
    cdp, js, until, press, mouse, logs, stopped,
    /** How much wider the page is than the window. Not `innerWidth`: a phone
     * zooms out until all of a page fits, and that grows with it. */
    sideways: async () => (await js("document.documentElement.scrollWidth")) - wide,
    /** From now on, only requests that read leave the browser. */
    readOnly: () => cdp("Fetch.enable", { patterns: [{ urlPattern: "*" }] }),
    /** Sets the size and what the system prefers: no movement, unless `still` is false. */
    view: async (width, height, { dark = false, scale = 1, still = true } = {}) => {
      wide = width;
      const phone = width < 700;
      await cdp("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: scale, mobile: phone });
      await cdp("Emulation.setTouchEmulationEnabled", { enabled: phone });
      await cdp("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: dark ? "dark" : "light" }, { name: "prefers-reduced-motion", value: still ? "reduce" : "no-preference" }] });
    },
    /** Opens an address and waits until the page has been drawn. */
    open: async (url) => {
      await cdp("Page.navigate", { url: "about:blank" });
      await cdp("Page.navigate", { url });
      await until("!!document.querySelector('#main h1') && !document.querySelector('#main').innerText.includes('Loading…') && document.querySelector('#main').children.length > 1", `${url} to be drawn`);
      await wait(120);
    },
    picture: async (path) => {
      const { data } = await cdp("Page.captureScreenshot", { format: "png" });
      if (path) writeFileSync(path, Buffer.from(data, "base64"));
      return data;
    },
    close: async () => {
      chrome.kill();
      await wait(300);
      rmSync(profile, { recursive: true, force: true });
    },
  };
}
