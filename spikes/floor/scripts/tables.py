# Regenerates the markdown tables of REPORT.md from spikes/results/floor-*.json, tmp/bench.log and results/floor-stack.tsv
import json
import re
from pathlib import Path
from typing import Any

here = str(Path(__file__).resolve().parent)
res = str(Path(here, "..", "..", "results"))
loads = {}
for line in Path(str(Path(here, "..", "tmp", "bench.log"))).read_text().splitlines():
    m = re.search(r"load: (\S+) \S+ \S+ load after: (\S+) \S+ \S+\s+(\S+)\s*$", line)
    if m:
        loads[m.group(3)] = (float(m.group(1)), float(m.group(2)))
names = sorted({p.name[6:-5] for p in Path(res).glob("floor-*-r[12].json")})
groups = {}
for n in names:
    groups.setdefault(re.sub(r"-r[12]$", "", n), []).append(n)


def stat(n: Any) -> tuple[Any, ...]:
    d = json.loads(Path(f"{res}/floor-{n}.json").read_text())
    ph = d["phases"]["main"]
    st = d["streams"]
    nt = d["notes"]
    per = nt.get("upload_ms_mean_per_stream_frame") or nt.get("scale_ms_mean_per_tile_frame")
    return (
        d["cpu_percent_of_one_core"],
        ph["frame_cpu_ms"]["mean"],
        ph["frame_cpu_ms"]["p95"],
        f"{sum(s['presented'] for s in st)}/{sum(s['produced'] for s in st)}",
        float(per),
        max(loads.get(n, (0, 0))),
        d["peak_rss_mib"],
    )


def section(title: Any, pred: Any) -> None:
    print(f"\n#### {title}\n")
    print(
        "| config | process CPU % of one core (r1 / r2) | frame cpu ms mean (r1 / r2), p95 of r2 | presented/produced, all streams (r1 / r2) | upload (gpu) or scale (cpu) ms per stream-frame (r1 / r2) | load1 max during run (r1 / r2) | peak RSS MiB |"
    )
    print("|---|---|---|---|---|---|---|")
    for g, v in groups.items():
        if not pred(g):
            continue
        s = [stat(n) for n in sorted(v)]

        def j(i: Any, f: Any = "{}", s: Any = s) -> str:
            return " / ".join(f.format(x[i]) for x in s)

        print(
            f"| {g} | {j(0, '{:.1f}')} | {j(1, '{:.2f}')}, {s[-1][2]:.2f} | {j(3)} | {j(4, '{:.2f}')} | {j(5, '{:.0f}')} | {s[-1][6]:.0f} |"
        )


section(
    "wgpu on llvmpipe (spike-floor), names: gpu-<upload format>-<streams>x<res>[-lp4 = LP_NUM_THREADS=4]",
    lambda g: g.startswith("gpu"),
)
section("CPU path, 1 thread (floor-cpu), names: cpu-<scaler>-t1-...", lambda g: g.startswith("cpu") and "-t1-" in g)
section(
    "CPU path, t8 = FLOOR_THREADS=8 and 8 own bands per tile (for the FIR scalers this nests inside fast_image_resize's own rayon use)",
    lambda g: g.startswith("cpu") and "-t8-" in g,
)
section(
    "CPU path, FIR scalers with FLOOR_BANDS=1 (only fast_image_resize's internal rayon split; t4b1 / t8b1 = 4 / 8 pool threads)",
    lambda g: g.startswith("cpu") and "b1-" in g,
)
