"""Usage: python3 -I tools/web_test.py PAGE_DIRECTORY SCREENSHOT_DIRECTORY

The page with the CPU renderer (`?renderer=cpu`) in headless Chromium: pixels are read from the canvas. Exits non-zero
when a check failed."""

import json
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import web_common as w

PAGE_SIZE = (1100, 800)
MIN_COLORS = 10
PAGE_TABS = (55, 135, 202, 264, 333, 400, 468, 541, 607, 681, 753)
COUNTER = (32, 60, 300, 24)
FIELD = (32, 390, 400, 32)
FIRST_RESIZE = (900, 600)
SECOND_RESIZE = (700, 500)
IDLE_SECONDS = 2.0
SNACKBAR_SECONDS = 15.0
OBSERVER = f"""(() => {{
  const canvas = document.querySelector("canvas");
  window.__colorsAtResize = [];
  new ResizeObserver(() => window.__colorsAtResize.push([canvas.width, canvas.height, {w.CANVAS_COLORS}])).observe(canvas);
}})()"""


def hash_of(cdp: w.Cdp, region: tuple[int, int, int, int]) -> int:
    return cdp.evaluate(w.region_hash(*region))


def metrics(width: int, height: int, scale: int = 1) -> dict[str, int]:
    return {"width": width, "height": height, "deviceScaleFactor": scale}


def start(url: str, pages: list[w.Cdp], browsers: list[w.Browser]) -> w.Cdp:
    browsers.append(w.Browser(["--disable-gpu"]))
    cdp = w.open_page(browsers[-1], url, metrics(*PAGE_SIZE), pages)
    w.expect("the canvas is the size of the page", w.canvas_size(cdp) == "1100x800", w.canvas_size(cdp))
    hello = w.request(cdp, "hello")
    window = (hello or {}).get("result", {}).get("window")
    size = window if isinstance(window, list) else [(window or {}).get("width")]
    w.expect("the page answers the control protocol", size[0] == PAGE_SIZE[0], json.dumps(window))
    w.settle()
    cdp.evaluate("window.zelazoPresented = 0")
    time.sleep(IDLE_SECONDS)
    idle = cdp.evaluate("window.zelazoPresented")
    w.expect("an idle page presents no frames", idle == 0, f"{idle} frames in {IDLE_SECONDS:.0f} s")
    w.screenshot(cdp, "web_first_frame.png")
    return cdp


def counter(cdp: w.Cdp) -> int:
    before = hash_of(cdp, COUNTER)
    w.click(cdp, 70, 72)
    w.settle()
    after = hash_of(cdp, COUNTER)
    w.expect("a click on the Primary button changes the counter text", before != after, f"{before} -> {after}")
    w.expect("the frame counter counts presented frames", cdp.evaluate("window.zelazoPresented") > 0)
    w.screenshot(cdp, "web_clicked.png")
    return after


def typing(cdp: w.Cdp) -> None:
    field_before = hash_of(cdp, FIELD)
    w.click(cdp, 300, 406)
    w.type_text(cdp, "hello")
    w.settle()
    field_after = hash_of(cdp, FIELD)
    w.expect("typing into the text field changes it", field_before != field_after, f"{field_before} -> {field_after}")
    w.expect(
        "the field's value in the protocol's tree is the typed text",
        w.field_value(cdp) == "hello",
        str(w.field_value(cdp)),
    )
    w.screenshot(cdp, "web_typed.png")
    cdp.send("Input.imeSetComposition", text="zo", selectionStart=2, selectionEnd=2)
    w.settle()
    composing = hash_of(cdp, FIELD)
    w.expect(
        "an input method's composition shows in the field", composing != field_after, f"{field_after} -> {composing}"
    )
    w.screenshot(cdp, "web_composing.png")
    cdp.send("Input.insertText", text="\u017c\u00f3")
    w.settle()
    committed = hash_of(cdp, FIELD)
    w.expect(
        "the committed text replaces the composition",
        committed not in (composing, field_after),
        f"{composing} -> {committed}",
    )
    w.expect(
        "the committed text is in the field's value", w.field_value(cdp) == "hello\u017c\u00f3", str(w.field_value(cdp))
    )
    w.screenshot(cdp, "web_committed.png")
    cdp.send("Browser.grantPermissions", permissions=["clipboardReadWrite", "clipboardSanitizedWrite"])
    w.chord(cdp, "a", "KeyA", 65)
    w.screenshot(cdp, "web_selected.png")
    w.chord(cdp, "c", "KeyC", 67)
    w.settle()
    copied = cdp.evaluate("navigator.clipboard.readText()", True)  # noqa: FBT003
    w.expect(
        "Ctrl+A, Ctrl+C put the field's text on the browser's clipboard",
        copied == "hello\u017c\u00f3",
        json.dumps(copied),
    )
    cdp.evaluate('navigator.clipboard.writeText("pasted")', True)  # noqa: FBT003
    w.chord(cdp, "v", "KeyV", 86, ["paste"])
    w.settle()
    pasted = hash_of(cdp, FIELD)
    w.expect("Ctrl+V pastes the browser's clipboard into the field", pasted != committed, f"{committed} -> {pasted}")
    w.expect("the pasted text replaced the selection", w.field_value(cdp) == "pasted", str(w.field_value(cdp)))
    w.screenshot(cdp, "web_pasted.png")


def cursors(cdp: w.Cdp) -> None:
    cursor = 'document.querySelector("canvas").style.cursor'
    cdp.send("Input.dispatchMouseEvent", type="mouseMoved", x=345, y=72)
    w.settle()
    over_button = cdp.evaluate(cursor)
    cdp.send("Input.dispatchMouseEvent", type="mouseMoved", x=300, y=406)
    w.settle()
    over_field = cdp.evaluate(cursor)
    w.expect(
        "the cursor follows what is under the pointer",
        (over_button, over_field) == ("pointer", "text"),
        f"{over_button}, {over_field}",
    )


def gallery_pages(cdp: w.Cdp) -> None:
    w.click(cdp, 202, 23)
    w.settle()
    data_page = hash_of(cdp, (20, 60, 1060, 700))
    cdp.send("Input.dispatchMouseEvent", type="mouseMoved", x=500, y=200)
    cdp.send("Input.dispatchMouseEvent", type="mouseWheel", x=500, y=200, deltaX=0, deltaY=300)
    w.settle()
    scrolled = hash_of(cdp, (20, 60, 1060, 700))
    w.expect("the wheel scrolls the Data page", scrolled != data_page, f"{data_page} -> {scrolled}")
    w.screenshot(cdp, "web_wheel.png")
    seen = set()
    for index, x in enumerate(PAGE_TABS):
        w.click(cdp, x, 23)
        w.settle(0.3)
        seen.add(hash_of(cdp, (0, 50, 1100, 650)))
        if index in (3, 6):
            w.screenshot(cdp, f"web_page_{index}.png")
    w.expect(
        "every page of the gallery draws a different screen",
        len(seen) == len(PAGE_TABS),
        f"{len(seen)} different of {len(PAGE_TABS)}",
    )
    w.expect("no page panicked", not w.panicked(cdp))


def touch_and_snackbar(cdp: w.Cdp, after: int) -> None:
    w.click(cdp, 55, 23)
    w.settle()
    w.tap(cdp, 70, 72)
    w.settle()
    tapped = hash_of(cdp, COUNTER)
    w.expect("a touch tap on the Primary button changes the counter text", tapped != after, f"{after} -> {tapped}")
    bottom = (0, 700, 1100, 100)
    quiet = hash_of(cdp, bottom)
    w.click(cdp, 345, 72)
    w.settle()
    snack = hash_of(cdp, bottom)
    w.expect("the reset link shows a snackbar", snack != quiet, f"{quiet} -> {snack}")
    w.screenshot(cdp, "web_snackbar.png")
    try:
        w.until("the snackbar's timer to hide it", lambda: hash_of(cdp, bottom) == quiet, SNACKBAR_SECONDS)
        hidden = True
    except w.CheckError:
        hidden = False
    w.expect("a task timer hides the snackbar again", hidden)


def resizing(cdp: w.Cdp) -> None:
    # Observers are called in the order they were made, so this one runs right after the page's own: a canvas cleared
    # by its new size and not yet painted shows here as one colour.
    cdp.evaluate(OBSERVER)
    cdp.send("Emulation.setDeviceMetricsOverride", mobile=False, **metrics(*FIRST_RESIZE))
    w.settle()
    cdp.send("Emulation.setDeviceMetricsOverride", mobile=False, **metrics(*SECOND_RESIZE))
    target = f"{SECOND_RESIZE[0]}x{SECOND_RESIZE[1]}"
    try:
        w.until("the canvas to follow the new size", lambda: w.canvas_size(cdp) == target, 5.0)
        resized = True
    except w.CheckError:
        resized = False
    w.expect("a resize of the page resizes the canvas", resized, w.canvas_size(cdp))
    colors = cdp.evaluate("window.__colorsAtResize")
    expected = [FIRST_RESIZE, SECOND_RESIZE]
    painted = len(colors) >= len(expected) + 1 and all(
        (width, height) == size and count > MIN_COLORS
        for (width, height, count), size in zip(colors[1:], expected, strict=False)
    )
    w.expect("a resize paints the new canvas at once, it is never shown stale or blank", painted, json.dumps(colors))
    w.settle()
    w.screenshot(cdp, "web_resized.png")


def scaled(url: str, pages: list[w.Cdp], browsers: list[w.Browser]) -> None:
    browsers.append(w.Browser(["--disable-gpu", "--force-device-scale-factor=2"]))
    sharp = w.open_page(browsers[-1], url, metrics(800, 600, 2), pages)
    w.expect(
        "a page at scale 2 has a canvas of twice the pixels", w.canvas_size(sharp) == "1600x1200", w.canvas_size(sharp)
    )
    w.screenshot(sharp, "web_scale2.png")


def run(url: str, pages: list[w.Cdp], browsers: list[w.Browser]) -> None:
    cdp = start(url, pages, browsers)
    after = counter(cdp)
    typing(cdp)
    cursors(cdp)
    gallery_pages(cdp)
    touch_and_snackbar(cdp, after)
    resizing(cdp)
    scaled(url, pages, browsers)


def main() -> int:
    page_dir, shots = sys.argv[1:3]
    w.configure(shots)
    server = w.serve(page_dir)
    url = f"http://{w.LOCALHOST}:{server.server_address[1]}/?renderer=cpu"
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
                w.screenshot(cdp, f"web_failure_{index}.png")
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
