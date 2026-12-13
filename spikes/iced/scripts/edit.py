import sys

p, a, b = sys.argv[1:4]
s = open(p).read()
if a not in s:
    msg = "pattern not found"
    raise SystemExit(msg)
open(p, "w").write(s.replace(a, b))
