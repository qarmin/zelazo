"""A scenario in the real window to start from (docs/WORKFLOW.md, "Perf scenarios"): the log_viewer example with
lines that keep arriving, scrolled, followed and filtered. An application has its own in `scripts/perf_window.py`, which
`perf.sh` starts with the binary and the directory of the run.

usage: example.py LOG_VIEWER_BINARY OUT_DIR   (needs a display; `summary.py OUT_DIR` reads the run)
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import driver
from driver import Recorder

EXPECTED_ARGC = 3
WHEEL_TURNS = 60
WHEEL_STEP = 120.0
FILTER = "upload"
FILTER_TIMEOUT_SECONDS = 10.0
POLL_SECONDS = 0.05
PHASES = {
    "scroll_wheel": "turning the wheel over the lines",
    "follow": "going back to the newest line",
    "filter_type": "typing into the filter",
    "filter_wait": "waiting for the filtered lines",
    "filter_clear": "emptying the filter",
}


def scenario(rec: Recorder) -> None:
    rec.group = "log"
    for _ in range(WHEEL_TURNS):
        rec.act("scroll_wheel", "scroll", target={"key": "log"}, dx=0.0, dy=-WHEEL_STEP)
    rec.click("follow", "follow")
    for letter in FILTER:
        rec.act("filter_type", "type_text", target={"key": "filter"}, text=letter)
    rec.wait_for("filter_wait", lambda: is_filtered(rec), FILTER_TIMEOUT_SECONDS, POLL_SECONDS)
    rec.click("filter_clear", "filter-clear")


def is_filtered(rec: Recorder) -> bool:
    """The status line starts with "120 of 4000 lines"."""
    _, tree = rec.window.call("tree", {"within": {"key": "status"}})
    shown, _, every, *_ = tree["nodes"][0]["text"].split()
    return int(shown) < int(every)


def main() -> None:
    if len(sys.argv) != EXPECTED_ARGC:
        sys.exit(__doc__)
    driver.run(sys.argv[1], Path(sys.argv[2]), ["--rate", "200"], PHASES, scenario)


main()
