import contextlib
import json
import re
from pathlib import Path
from typing import Any

rows = []
for f in sorted(Path("results").glob("iced-*.json")):
    n = f.name.split("iced-")[1][:-5]
    if re.match(r"^(t-|idle-auto|idle-cpu$)", n):
        continue
    d = json.loads(Path(f).read_text())
    notes = d["notes"]
    ph = d["phases"]

    def p(k: Any, key: Any, ph: Any = ph) -> Any:
        v = ph.get(k)
        return None if not v else v[key]

    main = None
    for k in ("main", "scroll"):
        if k in ph:
            main = ph[k]
            break
    st = d["streams"]
    pres = sum(s["presented"] for s in st)
    prod = sum(s["produced"] for s in st)
    ld = ""
    with contextlib.suppress(OSError):
        ld = f.with_suffix(".load").read_text().split("=")[-1].strip()
    fi = main["frame_interval_ms"] if main else None
    print(
        f"{n:38s} cpu%={d['cpu_percent_of_one_core']:6.1f} rss={d['peak_rss_mib']:5.0f} frames={d['frames_total']:6d} fcpu_p50={main['frame_cpu_ms']['p50'] if main else '-'} int_p50/p95={(fi['p50'], fi['p95']) if fi else '-'} pres/prod={pres}/{prod} {'load_end=' + ld if ld else ''} {notes.get('load_ms', '')} {notes.get('filter_1m_ms', '')} {notes.get('sort_value_1m_ms', '')}"
    )
