// Usage: node tools/web_test_gpu.mjs <page directory> <screenshot directory>
// The page with the GPU renderer (wgpu on WebGL 2, then on WebGPU) in headless Chromium with a software GL. A canvas of
// the GPU cannot be read back by the page, so pixels come from the browser's own screenshots. The headless shell's
// WebGPU canvas shows nothing in a screenshot even for a plain WebGPU clear (see docs/EXTERNAL_DEPS.md), so that run
// only checks that the device and the surface are made and that nothing fails.
import { spawn } from "node:child_process";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Cdp, chromePath, click, configure, expect, failures, request, screenshot, serve, settle, until } from "./web_common.mjs";

configure(...process.argv.slice(2));
const server = await serve();
const url = `http://127.0.0.1:${server.address().port}/`;
const browsers = [];
const pages = [];

const WEBGL_ARGS = ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"];
const WEBGPU_ARGS = ["--enable-unsafe-webgpu", "--enable-features=Vulkan", "--use-webgpu-adapter=swiftshader", ...WEBGL_ARGS];

async function open(extraArgs) {
  const profile = mkdtempSync(join(tmpdir(), "zelazo-chrome-"));
  const chrome = spawn(
    chromePath(),
    ["--no-sandbox", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--window-size=1100,800", ...extraArgs, "about:blank"],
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
  const port = new URL(endpoint).port;
  const created = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: "PUT" })).json();
  const socket = new WebSocket(created.webSocketDebuggerUrl);
  await new Promise((resolve) => socket.addEventListener("open", resolve));
  const cdp = new Cdp(socket);
  pages.push(cdp);
  await cdp.send("Runtime.enable");
  await cdp.send("Page.enable");
  await cdp.send("Emulation.setDeviceMetricsOverride", { mobile: false, width: 1100, height: 800, deviceScaleFactor: 1 });
  await cdp.send("Page.addScriptToEvaluateOnNewDocument", { source: "Error.stackTraceLimit = 80;" });
  await cdp.send("Page.navigate", { url });
  await until("the module to start", async () => (await cdp.evaluate("window.zelazoReady === true || window.zelazoError || false")) || false);
  expect("module started without an error", (await cdp.evaluate("window.zelazoError ?? null")) === null);
  return cdp;
}

// What the browser shows of the page, as the page itself decodes the screenshot: a hash of a region and the distinct colors in it.
async function look(cdp, x, y, width, height) {
  const { data } = await cdp.send("Page.captureScreenshot", { format: "png" });
  return cdp.evaluate(
    `(async () => {
      const image = new Image();
      image.src = "data:image/png;base64,${data}";
      await image.decode();
      const canvas = new OffscreenCanvas(image.width, image.height);
      const context = canvas.getContext("2d");
      context.drawImage(image, 0, 0);
      const pixels = context.getImageData(${x}, ${y}, ${width}, ${height}).data;
      let hash = 0;
      const colors = new Set();
      for (let i = 0; i < pixels.length; i += 4) {
        hash = (Math.imul(hash, 31) + pixels[i] + (pixels[i + 1] << 8) + (pixels[i + 2] << 16)) | 0;
        colors.add((pixels[i] << 16) | (pixels[i + 1] << 8) | pixels[i + 2]);
      }
      return { hash, colors: colors.size };
    })()`,
    true,
  );
}

const windowStats = async (cdp) => (await request(cdp, "window")).result;

let code = 1;
try {
  const cdp = await open(WEBGL_ARGS);
  const drawing = await until("the window's graphics device", async () => cdp.logs.find((line) => line.includes("drawn by wgpu;")) ?? false);
  expect("wgpu draws on WebGL 2 when WebGPU is not there", drawing.includes("Gl on"), drawing);
  const first = await until("a first frame", async () => {
    const shown = await look(cdp, 0, 0, 1100, 800);
    return shown.colors > 1 ? shown : false;
  });
  expect("the canvas has a drawn frame", first.colors > 20, `${first.colors} distinct colors`);
  await screenshot(cdp, "web_gpu_first_frame.png");
  const stats = await windowStats(cdp);
  expect("the protocol says the GPU draws", stats.renderer === "gpu", `${stats.renderer}, ${stats.backend}`);
  await settle();
  const before = (await windowStats(cdp)).presented_frames;
  await new Promise((resolve) => setTimeout(resolve, 2000));
  const idle = (await windowStats(cdp)).presented_frames - before;
  expect("an idle page presents no frames", idle === 0, `${idle} frames in 2 s`);
  const button = await look(cdp, 32, 60, 300, 24);
  await click(cdp, 70, 72);
  await settle();
  const clicked = await look(cdp, 32, 60, 300, 24);
  expect("a click on the Primary button changes the counter text", button.hash !== clicked.hash, `${button.hash} -> ${clicked.hash}`);
  const pages_seen = new Set();
  for (const x of [55, 135, 202]) {
    await click(cdp, x, 23);
    await new Promise((resolve) => setTimeout(resolve, 400));
    pages_seen.add((await look(cdp, 0, 50, 1100, 650)).hash);
  }
  expect("pages of the gallery draw different screens", pages_seen.size === 3, `${pages_seen.size} different of 3`);
  await screenshot(cdp, "web_gpu_page.png");
  expect("nothing panicked", !cdp.logs.some((line) => line.includes("panicked") || line.startsWith("exception")));

  const gpu = await open(WEBGPU_ARGS);
  const device = await until("the window's graphics device", async () => gpu.logs.find((line) => line.includes("drawn by wgpu;")) ?? false);
  expect("wgpu draws on WebGPU where the browser has it", device.includes("BrowserWebGpu"), device);
  await settle();
  const webgpu = await windowStats(gpu);
  expect("the protocol says the GPU draws on WebGPU", webgpu.renderer === "gpu", `${webgpu.renderer}, ${webgpu.backend}`);
  expect("nothing panicked on WebGPU", !gpu.logs.some((line) => line.includes("panicked") || line.startsWith("exception")));
  code = failures.length === 0 ? 0 : 1;
} catch (error) {
  console.error("FAIL", error.message);
  for (const [index, cdp] of pages.entries()) await screenshot(cdp, `web_gpu_failure_${index}.png`).catch(() => {});
} finally {
  for (const cdp of pages) for (const line of cdp.logs) console.error("console:", line);
  for (const chrome of browsers) chrome.kill();
  server.close();
}
process.exit(code);
