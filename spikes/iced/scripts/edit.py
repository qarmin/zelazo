import sys
from pathlib import Path

p, a, b = sys.argv[1:4]
s = Path(p).read_text()
if a not in s:
    msg = "pattern not found"
    raise SystemExit(msg)
Path(p).write_text(s.replace(a, b))
