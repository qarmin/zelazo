import json
import os
import re
from pathlib import Path

here = str(Path(__file__).resolve().parent)
results = os.path.join(here, "..", "..", "results")
loads = {}
for line in Path(os.path.join(here, "..", "tmp", "bench.log")).read_text().splitlines():
    m = re.match(r"load: (\S+) .*?load after: (\S+) .* (\S+)\s*$", line)
    if m:
        loads[m.group(3)] = (float(m.group(1)), float(m.group(2)))

print(
    "| run | cpu % of 1 core | frame cpu mean/p95 ms | presented/produced (sum) | upload or scale ms per stream-frame | other | load before/after |"
)
print("|---|---|---|---|---|---|---|")
for path in sorted(Path(results).glob("floor-*.json")):
    name = path.name[6:-5]
    if name not in loads:
        continue
    d = json.loads(Path(path).read_text())
    ph = d["phases"].get("main") or next(iter(d["phases"].values()))
    st = d["streams"]
    pr, pd = sum(s["presented"] for s in st), sum(s["produced"] for s in st)
    n = d["notes"]
    per = (
        n.get("upload_ms_mean_per_stream_frame")
        or n.get("scale_ms_mean_per_tile_frame")
        or n.get("draw_ms_mean_per_frame")
        or ""
    )
    other = n.get("acquire_encode_submit_present_ms_mean") or n.get("present_ms_mean") or ""
    f = ph["frame_cpu_ms"]
    load = loads[name]
    print(
        f"| {name} | {d['cpu_percent_of_one_core']} | {f['mean']:.2f} / {f['p95']:.2f} | {pr}/{pd} | {per} | {other} | {load[0]:.0f} / {load[1]:.0f} |"
    )
