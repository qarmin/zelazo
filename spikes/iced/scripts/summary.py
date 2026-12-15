import json
import sys
from pathlib import Path

for f in sys.argv[1:]:
    d = json.loads(Path(f).read_text())
    n = d["notes"]
    print(
        f.split("/")[-1],
        "wall",
        d["wall_secs"],
        "cpu%",
        d["cpu_percent_of_one_core"],
        "rss",
        d["peak_rss_mib"],
        "frames",
        d["frames_total"],
        "|",
        n.get("backend"),
    )
    for k, v in d["phases"].items():
        iv = v["frame_interval_ms"]
        print(
            "  ",
            k,
            v["frames"],
            "frame_cpu_ms p50/p95/max",
            v["frame_cpu_ms"]["p50"],
            v["frame_cpu_ms"]["p95"],
            v["frame_cpu_ms"]["max"],
            "| interval p50/p95/max",
            iv and (iv["p50"], iv["p95"], iv["max"]),
        )
    if d["streams"]:
        print("   streams presented/produced", [(s["presented"], s["produced"]) for s in d["streams"]])
    print("  notes", {k: v for k, v in n.items() if k not in ("frame_cpu_covers", "backend", "backend_request", "cpu")})
