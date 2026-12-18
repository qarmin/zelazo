// Usage: node tools/web_test.mjs <page directory> <screenshot directory>
// Serves the built page, loads it in headless Chromium over the DevTools protocol (no npm packages: Node's own
// WebSocket and fetch) and checks it. Exits non-zero on the first failed check.
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { mkdtempSync, readFileSync, writeFileSync, mkdirSync, readdirSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, extname } from "node:path";

const [pageDir, shotDir] = process.argv.slice(2);
const BROWSERS = process.env.PLAYWRIGHT_BROWSERS_PATH ?? "/opt/ms-playwright";
const MIME = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm" };
const READY_TIMEOUT_MS = 60000;

function chromePath() {
  for (const name of readdirSync(BROWSERS).filter((n) => n.startsWith("chromium_headless_shell-"))) {
    const path = join(BROWSERS, name, "chrome-headless-shell-linux64", "chrome-headless-shell");
    if (existsSync(path)) return path;
  }
  throw new Error(`no headless Chromium shell in ${BROWSERS}`);
}

function serve() {
  const server = createServer((request, response) => {
    const name = request.url === "/" ? "/index.html" : request.url.split("?")[0];
    try {
      const body = readFileSync(join(pageDir, name));
      response.writeHead(200, { "content-type": MIME[extname(name)] ?? "application/octet-stream" });
      response.end(body);
    } catch {
      response.writeHead(404).end();
    }
  });
  return new Promise((resolve) => server.listen(0, "127.0.0.1", () => resolve(server)));
}

class Cdp {
  constructor(socket) {
    this.socket = socket;
    this.next = 1;
    this.waiting = new Map();
    this.logs = [];
    socket.addEventListener("message", (event) => {
      const message = JSON.parse(event.data);
      if (message.id) {
        const { resolve, reject } = this.waiting.get(message.id);
        this.waiting.delete(message.id);
        message.error ? reject(new Error(JSON.stringify(message.error))) : resolve(message.result);
      } else if (message.method === "Runtime.consoleAPICalled") {
        this.logs.push(message.params.args.map((a) => a.value ?? a.description).join(" "));
      } else if (message.method === "Runtime.exceptionThrown") {
        this.logs.push("exception: " + JSON.stringify(message.params.exceptionDetails.exception?.description));
      }
    });
  }
  send(method, params = {}) {
    const id = this.next++;
    this.socket.send(JSON.stringify({ id, method, params }));
    return new Promise((resolve, reject) => this.waiting.set(id, { resolve, reject }));
  }
  async evaluate(expression) {
    const { result, exceptionDetails } = await this.send("Runtime.evaluate", { expression, returnByValue: true });
    if (exceptionDetails) throw new Error(JSON.stringify(exceptionDetails));
    return result.value;
  }
}

async function until(label, check, timeout = READY_TIMEOUT_MS) {
  const end = Date.now() + timeout;
  while (Date.now() < end) {
    const value = await check();
    if (value) return value;
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error(`timed out waiting for ${label}`);
}

const failures = [];
function expect(label, ok, detail = "") {
  console.error(`${ok ? "PASS" : "FAIL"} ${label}${detail ? ": " + detail : ""}`);
  if (!ok) failures.push(label);
}

async function screenshot(cdp, name) {
  const { data } = await cdp.send("Page.captureScreenshot", { format: "png" });
  mkdirSync(shotDir, { recursive: true });
  writeFileSync(join(shotDir, name), Buffer.from(data, "base64"));
}

const canvasColors = `(() => {
  const canvas = document.querySelector("canvas");
  if (!canvas) return -1;
  const { width, height } = canvas;
  const data = canvas.getContext("2d").getImageData(0, 0, width, height).data;
  const seen = new Set();
  for (let i = 0; i < data.length; i += 4 * 97) seen.add((data[i] << 16) | (data[i + 1] << 8) | data[i + 2]);
  return seen.size;
})()`;

const server = await serve();
const url = `http://127.0.0.1:${server.address().port}/`;
const profile = mkdtempSync(join(tmpdir(), "zelazo-chrome-"));
const chrome = spawn(
  chromePath(),
  ["--no-sandbox", "--disable-gpu", "--remote-debugging-port=0", `--user-data-dir=${profile}`,
   "--window-size=1100,800", "about:blank"],
  { stdio: ["ignore", "ignore", "pipe"] },
);
let code = 1;
let cdp;
try {
  const endpoint = await new Promise((resolve, reject) => {
    let text = "";
    chrome.stderr.on("data", (chunk) => {
      text += chunk;
      const found = text.match(/DevTools listening on (ws:\/\/\S+)/);
      if (found) resolve(found[1]);
    });
    chrome.on("exit", () => reject(new Error("Chromium exited:\n" + text)));
  });
  const port = new URL(endpoint).port;
  const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
  const page = targets.find((target) => target.type === "page");
  const socket = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve) => socket.addEventListener("open", resolve));
  cdp = new Cdp(socket);
  await cdp.send("Runtime.enable");
  await cdp.send("Page.enable");
  await cdp.send("Page.navigate", { url });
  await until("the module to start", async () => (await cdp.evaluate("window.zelazoReady === true || window.zelazoError || false")) || false);
  expect("module started without an error", (await cdp.evaluate("window.zelazoError ?? null")) === null);
  const colors = await until("a first frame", async () => {
    const count = await cdp.evaluate(canvasColors);
    return count > 1 ? count : false;
  });
  expect("the canvas has a drawn frame", colors > 1, `${colors} distinct colors sampled`);
  await screenshot(cdp, "web_first_frame.png");
  code = failures.length === 0 ? 0 : 1;
} catch (error) {
  console.error("FAIL", error.message);
  await screenshot(cdp, "web_failure.png").catch(() => {});
  console.error("canvas:", await cdp?.evaluate("(() => { const c = document.querySelector(\"canvas\"); return c ? JSON.stringify([c.width, c.height, c.getBoundingClientRect(), c.style.cssText, innerWidth, innerHeight]) : \"none\"; })()").catch(() => "?"));
} finally {
  for (const line of cdp?.logs ?? []) console.error("console:", line);
  chrome.kill();
  server.close();
}
process.exit(code);
