// Usage: node tools/web_test.mjs <page directory> <screenshot directory>
// The page with the CPU renderer (`?renderer=cpu`) in headless Chromium: pixels are read from the canvas. Exits non-zero on the first failed check.
import { spawn } from "node:child_process";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import {
  Cdp, canvasColors, chord, chromePath, click, configure, expect, failures, fieldValue, regionHash, request, screenshot, serve, settle, tap,
  typeText, until,
} from "./web_common.mjs";

configure(...process.argv.slice(2));
const server = await serve();
const url = `http://127.0.0.1:${server.address().port}/?renderer=cpu`;
const browsers = [];

async function launch(extraArgs = []) {
  const profile = mkdtempSync(join(tmpdir(), "zelazo-chrome-"));
  const chrome = spawn(
    chromePath(),
    ["--no-sandbox", "--disable-gpu", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--window-size=1100,800", ...extraArgs, "about:blank"],
    { stdio: ["ignore", "ignore", "pipe"] },
  );
  browsers.push(chrome);
  const endpoint = await new Promise((resolve, reject) => {
    let text = "";
    chrome.stderr.on("data", (chunk) => {
      text += chunk;
      const found = text.match(/DevTools listening on (ws:\/\/\S+)/);
      if (found) resolve(found[1]);
    });
    chrome.on("exit", () => reject(new Error("Chromium exited:\n" + text)));
  });
  return new URL(endpoint).port;
}

const canvasSize = (cdp) => cdp.evaluate(`(() => { const c = document.querySelector("canvas"); return c ? c.width + "x" + c.height : "none"; })()`);

async function openPage(port, url, metrics) {
  const created = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: "PUT" })).json();
  const socket = new WebSocket(created.webSocketDebuggerUrl);
  await new Promise((resolve) => socket.addEventListener("open", resolve));
  const cdp = new Cdp(socket);
  pages.push(cdp);
  await cdp.send("Runtime.enable");
  await cdp.send("Page.enable");
  await cdp.send("Emulation.setDeviceMetricsOverride", { mobile: false, ...metrics });
  await cdp.send("Page.addScriptToEvaluateOnNewDocument", { source: `Error.stackTraceLimit = 80;
    window.zelazoPresented = 0;
    const put = CanvasRenderingContext2D.prototype.putImageData;
    CanvasRenderingContext2D.prototype.putImageData = function (...args) { window.zelazoPresented++; return put.apply(this, args); };` });
  await cdp.send("Page.navigate", { url });
  await until("the module to start", async () => (await cdp.evaluate("window.zelazoReady === true || window.zelazoError || false")) || false);
  expect("module started without an error", (await cdp.evaluate("window.zelazoError ?? null")) === null);
  const colors = await until("a first frame", async () => {
    const count = await cdp.evaluate(canvasColors);
    return count > 1 ? count : false;
  });
  expect("the canvas has a drawn frame", colors > 1, `${colors} distinct colors sampled`);
  return cdp;
}

const pages = [];
let code = 1;
try {
  const port = await launch();
  const cdp = await openPage(port, url, { width: 1100, height: 800, deviceScaleFactor: 1 });
  expect("the canvas is the size of the page", (await canvasSize(cdp)) === "1100x800", await canvasSize(cdp));
  const hello = await request(cdp, "hello");
  expect("the page answers the control protocol", hello?.result?.window?.[0] === 1100 || hello?.result?.window?.width === 1100, JSON.stringify(hello?.result?.window));
  await settle();
  await cdp.evaluate("window.zelazoPresented = 0");
  await new Promise((resolve) => setTimeout(resolve, 2000));
  const idleFrames = await cdp.evaluate("window.zelazoPresented");
  expect("an idle page presents no frames", idleFrames === 0, `${idleFrames} frames in 2 s`);
  await screenshot(cdp, "web_first_frame.png");
  const before = await cdp.evaluate(regionHash(32, 60, 300, 24));
  await click(cdp, 70, 72);
  await settle();
  const after = await cdp.evaluate(regionHash(32, 60, 300, 24));
  expect("a click on the Primary button changes the counter text", before !== after, `${before} -> ${after}`);
  expect("the frame counter counts presented frames", (await cdp.evaluate("window.zelazoPresented")) > 0);
  await screenshot(cdp, "web_clicked.png");
  const fieldBefore = await cdp.evaluate(regionHash(32, 390, 400, 32));
  await click(cdp, 300, 406);
  await typeText(cdp, "hello");
  await settle();
  const fieldAfter = await cdp.evaluate(regionHash(32, 390, 400, 32));
  expect("typing into the text field changes it", fieldBefore !== fieldAfter, `${fieldBefore} -> ${fieldAfter}`);
  expect("the field's value in the protocol's tree is the typed text", (await fieldValue(cdp)) === "hello", await fieldValue(cdp));
  await screenshot(cdp, "web_typed.png");
  await cdp.send("Input.imeSetComposition", { text: "zo", selectionStart: 2, selectionEnd: 2 });
  await settle();
  const composing = await cdp.evaluate(regionHash(32, 390, 400, 32));
  expect("an input method's composition shows in the field", composing !== fieldAfter, `${fieldAfter} -> ${composing}`);
  await screenshot(cdp, "web_composing.png");
  await cdp.send("Input.insertText", { text: "\u017c\u00f3" });
  await settle();
  const committed = await cdp.evaluate(regionHash(32, 390, 400, 32));
  expect("the committed text replaces the composition", committed !== composing && committed !== fieldAfter, `${composing} -> ${committed}`);
  expect("the committed text is in the field's value", (await fieldValue(cdp)) === "hello\u017c\u00f3", await fieldValue(cdp));
  await screenshot(cdp, "web_committed.png");
  await cdp.send("Browser.grantPermissions", { permissions: ["clipboardReadWrite", "clipboardSanitizedWrite"] });
  await chord(cdp, "a", "KeyA", 65);
  await screenshot(cdp, "web_selected.png");
  await chord(cdp, "c", "KeyC", 67);
  await settle();
  const copied = await cdp.evaluate(`navigator.clipboard.readText()`, true);
  expect("Ctrl+A, Ctrl+C put the field's text on the browser's clipboard", copied === "hello\u017c\u00f3", JSON.stringify(copied));
  await cdp.evaluate(`navigator.clipboard.writeText("pasted")`, true);
  await chord(cdp, "v", "KeyV", 86, ["paste"]);
  await settle();
  const pasted = await cdp.evaluate(regionHash(32, 390, 400, 32));
  expect("Ctrl+V pastes the browser's clipboard into the field", pasted !== committed, `${committed} -> ${pasted}`);
  expect("the pasted text replaced the selection", (await fieldValue(cdp)) === "pasted", await fieldValue(cdp));
  await screenshot(cdp, "web_pasted.png");
  await cdp.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 345, y: 72 });
  await settle();
  const overButton = await cdp.evaluate(`document.querySelector("canvas").style.cursor`);
  await cdp.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 300, y: 406 });
  await settle();
  const overField = await cdp.evaluate(`document.querySelector("canvas").style.cursor`);
  expect("the cursor follows what is under the pointer", overButton === "pointer" && overField === "text", `${overButton}, ${overField}`);
  await click(cdp, 202, 23);
  await settle();
  const dataPage = await cdp.evaluate(regionHash(20, 60, 1060, 700));
  await cdp.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 500, y: 200 });
  await cdp.send("Input.dispatchMouseEvent", { type: "mouseWheel", x: 500, y: 200, deltaX: 0, deltaY: 300 });
  await settle();
  const scrolled = await cdp.evaluate(regionHash(20, 60, 1060, 700));
  expect("the wheel scrolls the Data page", scrolled !== dataPage, `${dataPage} -> ${scrolled}`);
  await screenshot(cdp, "web_wheel.png");
  const seen = new Set();
  for (const [index, x] of [55, 135, 202, 264, 333, 400, 468, 541, 607, 681, 753].entries()) {
    await click(cdp, x, 23);
    await new Promise((resolve) => setTimeout(resolve, 300));
    seen.add(await cdp.evaluate(regionHash(0, 50, 1100, 650)));
    if (index === 3 || index === 6) await screenshot(cdp, `web_page_${index}.png`);
  }
  expect("every page of the gallery draws a different screen", seen.size === 11, `${seen.size} different of 11`);
  expect("no page panicked", !cdp.logs.some((line) => line.includes("panicked") || line.startsWith("exception")));
  await click(cdp, 55, 23);
  await settle();
  await tap(cdp, 70, 72);
  await settle();
  const tapped = await cdp.evaluate(regionHash(32, 60, 300, 24));
  expect("a touch tap on the Primary button changes the counter text", tapped !== after, `${after} -> ${tapped}`);
  const bottom = regionHash(0, 700, 1100, 100);
  const quiet = await cdp.evaluate(bottom);
  await click(cdp, 345, 72);
  await settle();
  const snack = await cdp.evaluate(bottom);
  expect("the reset link shows a snackbar", snack !== quiet, `${quiet} -> ${snack}`);
  await screenshot(cdp, "web_snackbar.png");
  const hidden = await until("the snackbar's timer to hide it", async () => ((await cdp.evaluate(bottom)) === quiet ? true : false), 15000).catch(() => false);
  expect("a task timer hides the snackbar again", hidden);
  // Observers are called in the order they were made, so this one runs right after the page's own: a canvas cleared by its new size and not yet painted shows here as one colour.
  await cdp.evaluate(`(() => {
    const canvas = document.querySelector("canvas");
    window.__colorsAtResize = [];
    new ResizeObserver(() => window.__colorsAtResize.push([canvas.width, canvas.height, ${canvasColors}])).observe(canvas);
  })()`);
  await cdp.send("Emulation.setDeviceMetricsOverride", { width: 900, height: 600, deviceScaleFactor: 1, mobile: false });
  await settle();
  await cdp.send("Emulation.setDeviceMetricsOverride", { width: 700, height: 500, deviceScaleFactor: 1, mobile: false });
  const resized = await until("the canvas to follow the new size", async () => ((await canvasSize(cdp)) === "700x500" ? true : false), 5000).catch(() => false);
  expect("a resize of the page resizes the canvas", resized, await canvasSize(cdp));
  const colors = await cdp.evaluate("window.__colorsAtResize");
  expect("a resize paints the new canvas at once, it is never shown stale or blank", colors.length >= 2 && colors.slice(1).every(([width, height, count], index) => width === [900, 700][index] && height === [600, 500][index] && count > 10), JSON.stringify(colors));
  await settle();
  await screenshot(cdp, "web_resized.png");

  const sharpPort = await launch(["--force-device-scale-factor=2"]);
  const sharp = await openPage(sharpPort, url, { width: 800, height: 600, deviceScaleFactor: 2 });
  expect("a page at scale 2 has a canvas of twice the pixels", (await canvasSize(sharp)) === "1600x1200", await canvasSize(sharp));
  await screenshot(sharp, "web_scale2.png");
  code = failures.length === 0 ? 0 : 1;
} catch (error) {
  console.error("FAIL", error.message);
  for (const [index, cdp] of pages.entries()) await screenshot(cdp, `web_failure_${index}.png`).catch(() => {});
} finally {
  for (const cdp of pages) for (const line of cdp.logs) console.error("console:", line);
  for (const chrome of browsers) chrome.kill();
  server.close();
}
process.exit(code);
