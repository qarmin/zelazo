import glob
import json
import os

for f in sorted(glob.glob("../results/gpui-*.json")):
    n = os.path.basename(f)[5:-5]
    if n.endswith("try") or n == "load":
        continue
    d = json.load(open(f))
    s = f"{n:28} wall {d['wall_secs']:.1f} cpu% {d['cpu_percent_of_one_core']:6.1f} rss {d['peak_rss_mib']:.0f}MiB frames {d['frames_total']}"
    print(s)
    for k, v in d["phases"].items():
        c, i = v["frame_cpu_ms"], v["frame_interval_ms"]
        print(
            f"    {k:10} n={v['frames']:4} cpu_ms mean {c['mean']:.2f} p95 {c['p95']:.2f} max {c['max']:.2f}"
            + (f" | interval mean {i['mean']:.1f} p95 {i['p95']:.1f}" if i else "")
        )
    if d["streams"]:
        print("    streams presented/produced:", " ".join(f"{x['presented']}/{x['produced']}" for x in d["streams"]))
    nt = {k: v for k, v in d["notes"].items() if k not in ("backend", "frame_cpu_covers")}
    if nt:
        print("    notes:", nt)
