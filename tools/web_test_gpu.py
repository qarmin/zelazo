"""Usage: python3 -I tools/web_test_gpu.py PAGE_DIRECTORY SCREENSHOT_DIRECTORY

The page with the GPU renderer (wgpu on WebGL 2, then on WebGPU) in headless Chromium with a software GL. A canvas of
the GPU cannot be read back by the page, so pixels come from the browser's own screenshots. The headless shell's
WebGPU canvas shows nothing in a screenshot even for a plain WebGPU clear (see docs/EXTERNAL_DEPS.md), so that run
only checks that the device and the surface are made and that nothing fails."""

import sys
import time
from pathlib import Path
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parent))

import web_common as w

WEBGL_ARGS = ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"]
WEBGPU_ARGS = ["--enable-unsafe-webgpu", "--enable-features=Vulkan", "--use-webgpu-adapter=swiftshader", *WEBGL_ARGS]
DEVICE_LOG = "drawn by wgpu;"
IDLE_SECONDS = 2.0
MIN_COLORS = 20
PAGE_TABS = (55, 135, 202)
LOOK = """(async () => {
  const image = new Image();
  image.src = "data:image/png;base64,%s";
  await image.decode();
  const canvas = new OffscreenCanvas(image.width, image.height);
  const context = canvas.getContext("2d");
  context.drawImage(image, 0, 0);
  const pixels = context.getImageData(%d, %d, %d, %d).data;
  let hash = 0;
  const colors = new Set();
  for (let i = 0; i < pixels.length; i += 4) {
    hash = (Math.imul(hash, 31) + pixels[i] + (pixels[i + 1] << 8) + (pixels[i + 2] << 16)) | 0;
    colors.add((pixels[i] << 16) | (pixels[i + 1] << 8) | pixels[i + 2]);
  }
  return { hash, colors: colors.size };
})()"""


def look(cdp: w.Cdp, x: int, y: int, width: int, height: int) -> dict[str, int]:
    """What the browser shows of the page, as the page itself decodes the screenshot: a hash of a region and its distinct colors."""
    data = cdp.send("Page.captureScreenshot", format="png")["data"]
    return cdp.evaluate(LOOK % (data, x, y, width, height), True)  # noqa: FBT003


def stats(cdp: w.Cdp) -> dict[str, Any]:
    return (w.request(cdp, "window") or {}).get("result", {})


def device_line(cdp: w.Cdp) -> str:
    return w.until(
        "the window's graphics device", lambda: next((line for line in cdp.logs if DEVICE_LOG in line), False)
    )


def run(url: str, pages: list[w.Cdp], browsers: list[w.Browser]) -> None:
    browsers.append(w.Browser(WEBGL_ARGS))
    cdp = w.open_page(browsers[-1], url, {"width": 1100, "height": 800, "deviceScaleFactor": 1}, pages, canvas=False)
    drawing = device_line(cdp)
    w.expect("wgpu draws on WebGL 2 when WebGPU is not there", "Gl on" in drawing, drawing)
    first = w.until("a first frame", lambda: (shown := look(cdp, 0, 0, 1100, 800))["colors"] > 1 and shown)
    w.expect("the canvas has a drawn frame", first["colors"] > MIN_COLORS, f"{first['colors']} distinct colors")
    w.screenshot(cdp, "web_gpu_first_frame.png")
    window = stats(cdp)
    w.expect(
        "the protocol says the GPU draws",
        window.get("renderer") == "gpu",
        f"{window.get('renderer')}, {window.get('backend')}",
    )
    w.settle()
    before = stats(cdp)["presented_frames"]
    time.sleep(IDLE_SECONDS)
    idle = stats(cdp)["presented_frames"] - before
    w.expect("an idle page presents no frames", idle == 0, f"{idle} frames in {IDLE_SECONDS:.0f} s")
    button = look(cdp, 32, 60, 300, 24)
    w.click(cdp, 70, 72)
    w.settle()
    clicked = look(cdp, 32, 60, 300, 24)
    w.expect(
        "a click on the Primary button changes the counter text",
        button["hash"] != clicked["hash"],
        f"{button['hash']} -> {clicked['hash']}",
    )
    seen = set()
    for x in PAGE_TABS:
        w.click(cdp, x, 23)
        w.settle(0.4)
        seen.add(look(cdp, 0, 50, 1100, 650)["hash"])
    w.expect(
        "pages of the gallery draw different screens",
        len(seen) == len(PAGE_TABS),
        f"{len(seen)} different of {len(PAGE_TABS)}",
    )
    w.screenshot(cdp, "web_gpu_page.png")
    w.expect("nothing panicked", not w.panicked(cdp))

    browsers.append(w.Browser(WEBGPU_ARGS))
    gpu = w.open_page(browsers[-1], url, {"width": 1100, "height": 800, "deviceScaleFactor": 1}, pages, canvas=False)
    device = device_line(gpu)
    w.expect("wgpu draws on WebGPU where the browser has it", "BrowserWebGpu" in device, device)
    w.settle()
    webgpu = stats(gpu)
    w.expect(
        "the protocol says the GPU draws on WebGPU",
        webgpu.get("renderer") == "gpu",
        f"{webgpu.get('renderer')}, {webgpu.get('backend')}",
    )
    w.expect("nothing panicked on WebGPU", not w.panicked(gpu))


def main() -> int:
    page_dir, shots = sys.argv[1:3]
    w.configure(shots)
    server = w.serve(page_dir)
    url = f"http://{w.LOCALHOST}:{server.server_address[1]}/"
    pages: list[w.Cdp] = []
    browsers: list[w.Browser] = []
    code = 1
    try:
        run(url, pages, browsers)
        code = 0 if not w.failures else 1
    except (w.CheckError, OSError) as error:
        print("FAIL", error, file=sys.stderr)
        for index, cdp in enumerate(pages):
            try:
                w.screenshot(cdp, f"web_gpu_failure_{index}.png")
            except (w.CheckError, OSError):
                continue
    finally:
        for cdp in pages:
            for line in cdp.logs:
                print("console:", line, file=sys.stderr)
        for browser in browsers:
            browser.close()
        server.shutdown()
    return code


if __name__ == "__main__":
    sys.exit(main())
