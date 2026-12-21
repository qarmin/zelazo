"""Usage: python3 -I tools/web_test_eguirs.py PAGE_DIRECTORY SCREENSHOT_DIRECTORY

The eguirs page (built with `WEB_APP=eguirs`) with the CPU renderer in headless Chromium: it must start, draw, answer the
control protocol, react to a click and not panic. Exits non-zero when a check failed."""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import web_common as w

PAGE_SIZE = {"width": 1280, "height": 800, "deviceScaleFactor": 1}
ABOUT_TOGGLE = (1190, 110)


def run(url: str, pages: list[w.Cdp], browsers: list[w.Browser]) -> None:
    browsers.append(w.Browser(["--disable-gpu"]))
    cdp = w.open_page(browsers[-1], url, PAGE_SIZE, pages)
    w.expect("the page answers the control protocol", w.request(cdp, "hello") is not None)
    w.settle()
    w.screenshot(cdp, "web_eguirs_first.png")
    before = cdp.evaluate(w.region_hash(0, 0, PAGE_SIZE["width"], PAGE_SIZE["height"]))
    w.click(cdp, *ABOUT_TOGGLE)
    w.settle()
    after = cdp.evaluate(w.region_hash(0, 0, PAGE_SIZE["width"], PAGE_SIZE["height"]))
    w.expect("a click changes the page", before != after)
    w.screenshot(cdp, "web_eguirs_clicked.png")
    w.expect("no panic in the console", not w.panicked(cdp))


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
