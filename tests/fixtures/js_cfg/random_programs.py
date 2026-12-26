#!/usr/bin/env python3
"""rnd6.py OUT COUNT SEED LEVEL: random programs with stores INSIDE expressions. LEVEL 1: no loop, no try; 2: loops; 3: try too.
`vx(N)`/`vy(N)` make the value of store N with a free truth value, `rx(N, x)`/`ry(N, y)` read; every test is free. JS, TS and TSX."""
import os, random, sys
OUT, N, SEED, LEVEL = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4])
os.makedirs(OUT, exist_ok=True); R = random.Random(SEED)
ind = lambda b: ["  " + l for l in b]
def st(): v = R.choice("xxxy"); return "%s = v%s(@)" % (v, v)
def rd(): v = R.choice("xxxy"); return "r%s(@, %s)" % (v, v)
def lg(): v = R.choice("xxxy"); return "%s %s v%s(@)" % (v, R.choice(["&&=", "||=", "??="]), v)
def ex(d):
    k = R.random()
    if d <= 0 or k < .30: return R.choice(["c()", "c()", rd(), "(%s)" % st(), "(%s)" % st()])
    a, b = ex(d - 1), ex(d - 1)
    if k < .44: return "%s && %s" % (a, b) if "||" not in a + b and "??" not in a + b else "(%s) && (%s)" % (a, b)
    if k < .54: return "(%s) || (%s)" % (a, b)
    if k < .60: return "(N() ?? (%s))" % a
    if k < .65: return "!(%s)" % a
    if k < .75: return "((%s) ? %s : %s)" % (ex(d - 1), a, b)
    if k < .79: return "(%s, %s)" % (a, b)
    if k < .83: return "(%s)" % lg()
    if k < .87: return "O()?.m(%s)" % a
    if k < .90: return "(%s)?.k" % st()
    if k < .92: return "(%s)?.[%s]" % (st(), a)
    if k < .94: return "O()?.m(1).n(%s)" % a
    if k < .96: return "(O()?.m(1)).n(%s)" % a
    return "foo(%s, %s)" % (a, b)
def pat(): return R.choice(["const { a: z@ = (%s) } = Q();", "const [z@ = (%s)] = W();", "const { [K(%s)]: z@ } = Q();"]) % st()
def simple(loops, sw):
    k = R.random()
    if k < .34: return st() + ";"
    if k < .50: return rd() + ";"
    if k < .62: return ex(2) + ";"
    if k < .68: return lg() + ";"
    if k < .73: return "const z@ = %s;" % ex(1)
    if k < .77: return pat()
    if k < .81: return "if (%s) %s;" % (ex(1), st())
    if k < .85: return "%s; %s;" % (R.choice([st(), rd()]), R.choice([st(), rd()]))
    if k < .88: return "return foo(%s);" % ex(1)
    if k < .91: return "if (%s) return;" % ex(1)
    if (loops or sw) and k < .96: return "if (%s) break;" % ex(1)
    if loops: return "if (c()) continue;"
    return rd() + ";"
def stmt(d, loops, sw):
    k = R.random()
    if d <= 0 or k < .50: return [simple(loops, sw)]
    if k < .74:
        r = ["if (%s) {" % ex(2)] + ind(block(d - 1, loops, sw)); q = R.random()
        if q < .4: return r + ["}"]
        return r + (["} else {"] if q < .8 else ["} else if (%s) {" % ex(1)]) + ind(block(d - 1, loops, sw)) + ["}"]
    if k < .86 or LEVEL == 1:
        r, n = ["switch (E(%s)) {" % ex(1)], R.randint(1, 3); at = R.randint(0, n) if R.random() < .6 else -1
        for i in range(n + 1):
            if i == at: r += ["  default:"] + ind(ind(block(d - 1, loops, True)))
            if i < n: r += ["  case M(%s):" % ex(1)] + ind(ind(R.choice([[], block(d - 1, loops, True), block(d - 1, loops, True)]) + R.choice([[], ["break;"]])))
        return r + ["}"]
    if k < .93 or LEVEL == 2:
        h = R.choice(["while (%s)" % ex(1), "for (; %s; %s)" % (ex(1), ex(1)), "for (const k@ of it())", "do", "while (true)"])
        return [h + " {"] + ind(block(d - 1, loops + 1, False)) + ["} while (%s);" % ex(1) if h == "do" else "}"]
    g = lambda: R.choice([[], ["G().v;"], ["t();"]])
    r, q = ["try {"] + ind(g() + block(d - 1, 0, False) + g()), R.random()
    if q < .8: r += ["} catch (e) {"] + ind(block(d - 1, loops, False))
    if q > .6: r += ["} finally {"] + ind(block(d - 1, 0, False))
    return r + ["}"]
def block(d, loops, sw): return [l for _ in range(R.randint(1, 3)) for l in stmt(d, loops, sw)]
made = 0
while made < N:
    b = block(3, 0, False); t = "\n".join(b)
    if len(b) > 26 or (LEVEL == 2 and not any(w in t for w in ("while (", "for ("))) or (LEVEL == 3 and "try {" not in t): continue
    made += 1; ty = ": any" if made % 3 else ""
    text = "\n".join(["function f(y%s) {" % ty, "  let x%s = vx(@);" % ty] + ind(b) + ["  rx(@, x);", "  ry(@, y);", "}"]); i = [0]
    out = []
    for ch in text: out.append(str(i.__setitem__(0, i[0] + 1) or i[0]) if ch == "@" else ch)
    open(os.path.join(OUT, "q%05d.%s" % (made, ("js", "ts", "tsx")[made % 3])), "w").write("".join(out) + "\n")
