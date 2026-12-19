// Helpers of the browser tests (`web_test.mjs`, `web_test_gpu.mjs`): a static server for the built page, Chromium over the
// DevTools protocol (no npm packages: Node's own WebSocket and fetch), the checks and the input events.
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { mkdtempSync, readFileSync, writeFileSync, mkdirSync, readdirSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, extname } from "node:path";

export let pageDir;
export let shotDir;
export function configure(page, shots) {
  pageDir = page;
  shotDir = shots;
}
const BROWSERS = process.env.PLAYWRIGHT_BROWSERS_PATH ?? "/opt/ms-playwright";
const MIME = { ".html": "text/html", ".js": "text/javascript", ".wasm": "application/wasm" };
export const READY_TIMEOUT_MS = 60000;

export function chromePath() {
  for (const name of readdirSync(BROWSERS).filter((n) => n.startsWith("chromium_headless_shell-"))) {
    const path = join(BROWSERS, name, "chrome-headless-shell-linux64", "chrome-headless-shell");
    if (existsSync(path)) return path;
  }
  throw new Error(`no headless Chromium shell in ${BROWSERS}`);
}

export function serve() {
  const server = createServer((request, response) => {
    const path = request.url.split("?")[0];
    const name = path === "/" ? "/index.html" : path;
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

export class Cdp {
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
  async evaluate(expression, awaitPromise = false) {
    const { result, exceptionDetails } = await this.send("Runtime.evaluate", { expression, returnByValue: true, awaitPromise });
    if (exceptionDetails) throw new Error(JSON.stringify(exceptionDetails));
    return result.value;
  }
}

export async function until(label, check, timeout = READY_TIMEOUT_MS) {
  const end = Date.now() + timeout;
  while (Date.now() < end) {
    const value = await check();
    if (value) return value;
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error(`timed out waiting for ${label}`);
}

export const failures = [];
export function expect(label, ok, detail = "") {
  console.error(`${ok ? "PASS" : "FAIL"} ${label}${detail ? ": " + detail : ""}`);
  if (!ok) failures.push(label);
}

export async function screenshot(cdp, name) {
  const { data } = await cdp.send("Page.captureScreenshot", { format: "png" });
  mkdirSync(shotDir, { recursive: true });
  writeFileSync(join(shotDir, name), Buffer.from(data, "base64"));
}

export const canvasColors = `(() => {
  const canvas = document.querySelector("canvas");
  if (!canvas) return -1;
  const { width, height } = canvas;
  const data = canvas.getContext("2d").getImageData(0, 0, width, height).data;
  const seen = new Set();
  for (let i = 0; i < data.length; i += 4 * 97) seen.add((data[i] << 16) | (data[i + 1] << 8) | data[i + 2]);
  return seen.size;
})()`;

export const regionHash = (x, y, width, height) => `(() => {
  const canvas = document.querySelector("canvas");
  const data = canvas.getContext("2d").getImageData(${x}, ${y}, ${width}, ${height}).data;
  let hash = 0;
  for (let i = 0; i < data.length; i++) hash = (Math.imul(hash, 31) + data[i]) | 0;
  return hash;
})()`;

let requestId = 0;
export async function fieldValue(cdp) {
  const { result } = await request(cdp, "tree", { interactive: true });
  return result.nodes.find((node) => node.key === "name")?.state?.value?.text;
}

export async function request(cdp, method, params = {}) {
  const line = JSON.stringify({ jsonrpc: "2.0", id: ++requestId, method, params });
  const answer = await cdp.evaluate(`zelazoRequest(${JSON.stringify(line)})`, true);
  return answer === null ? null : JSON.parse(answer);
}

export const settle = () => new Promise((resolve) => setTimeout(resolve, 500));

export async function click(cdp, x, y) {
  const at = { x, y, button: "left", clickCount: 1 };
  await cdp.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y });
  await cdp.send("Input.dispatchMouseEvent", { type: "mousePressed", ...at });
  await cdp.send("Input.dispatchMouseEvent", { type: "mouseReleased", ...at });
}

export async function chord(cdp, key, code, keyCode, commands = []) {
  // Control goes first, as on a keyboard: winit's web backend reports a key's modifiers only after the key itself.
  const control = { key: "Control", code: "ControlLeft", windowsVirtualKeyCode: 17, modifiers: 2 };
  const ctrl = { key, code, windowsVirtualKeyCode: keyCode, modifiers: 2, commands };
  await cdp.send("Input.dispatchKeyEvent", { type: "rawKeyDown", ...control });
  await cdp.send("Input.dispatchKeyEvent", { type: "rawKeyDown", ...ctrl });
  await cdp.send("Input.dispatchKeyEvent", { type: "keyUp", ...ctrl, commands: [] });
  await cdp.send("Input.dispatchKeyEvent", { type: "keyUp", key: "Control", code: "ControlLeft", windowsVirtualKeyCode: 17 });
}

export async function tap(cdp, x, y) {
  await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x, y }] });
  await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
}

export async function typeText(cdp, text) {
  for (const char of text) {
    await cdp.send("Input.dispatchKeyEvent", { type: "keyDown", key: char, text: char });
    await cdp.send("Input.dispatchKeyEvent", { type: "keyUp", key: char });
  }
}

