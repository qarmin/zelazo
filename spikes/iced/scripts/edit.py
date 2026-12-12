import sys
p,a,b=sys.argv[1:4]
s=open(p).read()
assert a in s
open(p,'w').write(s.replace(a,b))
