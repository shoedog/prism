#!/usr/bin/env python3
"""Variant matrix generator (track stmt-span). Emits one file per language and rows.tsv.
Row = (id, truth, class, text). In text: a line ending in ' <<SRC' is the source seed line, ' <<SINK' the sink line.
truth: R = the value of `src` reaches the sink argument at run time; N = it does not.
class: W = value wrapped off the target line, S = same-line pair (over-join candidate), D = deferred region,
       P = parallel/element-wise, C = control (one-line header+body), X = control row (one-line, must stay), I = interprocedural."""
import os, sys
PY = [
("p01","R","X","def r(src): <<SRC\n    t = wrap(src, 1)\n    sink(t) <<SINK"),
("p02","R","W","def r(src): <<SRC\n    t = wrap(\n        src,\n        1,\n    )\n    sink(t) <<SINK"),
("p03","R","X","def r(src): <<SRC\n    t = wrap(src,\n             1)\n    sink(t) <<SINK"),
("p04","R","W","def r(src): <<SRC\n    t = (\n        src\n        + 1\n    )\n    sink(t) <<SINK"),
("p05","R","W","def r(src): <<SRC\n    t = \\\n        src + 1\n    sink(t) <<SINK"),
("p06","R","W","def r(src): <<SRC\n    t = (\n        src\n        .strip()\n        .lower()\n    )\n    sink(t) <<SINK"),
("p06x","R","X","def r(src): <<SRC\n    t = src.strip().lower()\n    sink(t) <<SINK"),
("p07","R","W","def r(src, base): <<SRC\n    t = (base\n         .join(src)\n         )\n    sink(t) <<SINK"),
("p08","R","W","def r(src): <<SRC\n    t = (\"a\"\n         + src)\n    sink(t) <<SINK"),
("p09","R","W","def r(src): <<SRC\n    t = (\n        f\"a{src}\"\n        f\"b\"\n    )\n    sink(t) <<SINK"),
("p10","R","W","def r(src, flag): <<SRC\n    t = (\n        src\n        if flag\n        else 0\n    )\n    sink(t) <<SINK"),
("p11","R","W","def r(src): <<SRC\n    t = u = wrap(\n        src\n    )\n    sink(u) <<SINK"),
("p12","R","W","def r(src): <<SRC\n    t = \"\"\n    t += wrap(\n        src\n    )\n    sink(t) <<SINK"),
("p13a","R","W","def r(src): <<SRC\n    t, u = (\n        src,\n        1,\n    )\n    sink(t) <<SINK"),
("p13b","N","P","def r(src): <<SRC\n    t, u = (\n        src,\n        1,\n    )\n    sink(u) <<SINK"),
("p14","R","W","def r(src): <<SRC\n    t, u = pair(\n        src\n    )\n    sink(u) <<SINK"),
("p15","N","P","def r(src): <<SRC\n    t, u = src, 1\n    sink(u) <<SINK"),
("p16","R","W","def r(src): <<SRC\n    with opener(\n        src\n    ) as t:\n        sink(t) <<SINK"),
("p17","R","W","def r(src): <<SRC\n    for t in items(\n        src\n    ):\n        sink(t) <<SINK"),
("p17x","R","X","def r(src): <<SRC\n    for t in items(src):\n        sink(t) <<SINK"),
("p18","R","W","def r(src): <<SRC\n    if (t := wrap(\n        src\n    )):\n        sink(t) <<SINK"),
("p19","R","I","def h_p19(a):\n    return wrap(\n        a\n    )\n\ndef r(src): <<SRC\n    t = h_p19(src)\n    sink(t) <<SINK"),
("p19x","R","I","def h_p19x(a):\n    return wrap(a)\n\ndef r(src): <<SRC\n    t = h_p19x(src)\n    sink(t) <<SINK"),
("p21","R","I","def h_p21(a, b):\n    sink(a) <<SINK\n\ndef r(src): <<SRC\n    h_p21(\n        src,\n        1,\n    )"),
("p21b","R","I","def h_p21b(a, b):\n    return a\n\ndef r(src): <<SRC\n    t = h_p21b(\n        src,\n        1,\n    )\n    sink(t) <<SINK"),
("p22a","N","D","def r(src): <<SRC\n    t = lambda: src\n    sink(t) <<SINK"),
("p22b","N","D","def r(src): <<SRC\n    t = make(\n        lambda: src,\n        1,\n    )\n    sink(t) <<SINK"),
("p22c","R","W","def r(src): <<SRC\n    t = wrap(\n        src,\n        key=lambda v: v.x,\n    )\n    sink(t) <<SINK"),
("p23a","R","W","def r(src): <<SRC\n    t = [\n        g(q)\n        for q in src\n    ]\n    sink(t) <<SINK"),
("p23b","N","D","def r(src): <<SRC\n    q = src\n    t = [q for q in clean()]\n    sink(t) <<SINK"),
("p24","N","S","def r(src): <<SRC\n    a = wrap(src); t = clean()\n    sink(t) <<SINK"),
("p25","N","C","def r(src): <<SRC\n    t = 0\n    if src: t = clean()\n    sink(t) <<SINK"),
("p27","R","W","def r(src): <<SRC\n    t = {\n        \"k\": src,\n    }\n    sink(t) <<SINK"),
("p28","R","W","def r(src): <<SRC\n    t = wrap(\n        a=src,\n    )\n    sink(t) <<SINK"),
("p34","R","W","def r(src): <<SRC\n    t = \"a %s\" % (\n        src,\n    )\n    sink(t) <<SINK"),
("p36","N","S","def r(src): <<SRC\n    a = wrap(\n        src\n    ); t = clean()\n    sink(t) <<SINK"),
("p37","R","W","def r(src, d): <<SRC\n    d[\n        \"k\"\n    ] = src\n    sink(d) <<SINK"),
("p38","R","W","def r(src): <<SRC\n    t: str = wrap(\n        src,\n    )\n    sink(t) <<SINK"),
("p39","R","W","async def r(src): <<SRC\n    t = await wrap(\n        src,\n    )\n    sink(t) <<SINK"),
("p40","N","K","def h_p40(a):\n    return clean()\n\ndef r(src): <<SRC\n    t = h_p40(src)\n    sink(t) <<SINK"),
("p41","N","K","def h_p41(a):\n    return clean()\n\ndef r(src): <<SRC\n    t = h_p41(\n        src,\n    )\n    sink(t) <<SINK"),
("p42","R","X","def r(src): <<SRC\n    d = {}\n    d[src] = 1\n    sink(d) <<SINK"),
("p43","N","P","def r(src): <<SRC\n    with opener(src) as a, opener(clean()) as t:\n        sink(t) <<SINK"),
("p44","N","A","def r( src, other): <<SRC\n    sink(other) <<SINK"),
# Addendum rows (DESIGN fold round 1, ADDENDUM-rows.md) and round-2 controls; class Z. Appended so earlier lines stay.
("pa01","R","Z","def r(src): <<SRC\n    t = (u := src)\n    sink(t) <<SINK"),
("pa01u","R","Z","def r(src): <<SRC\n    t = (u := src)\n    sink(u) <<SINK"),
("pa02","R","Z","def r(src): <<SRC\n    @decorate(src)\n    def f(): pass\n    sink(f) <<SINK"),
("pa02b","R","Z","def r(src): <<SRC\n    @decorate(\n        src)\n    def f(): pass\n    sink(f) <<SINK"),
("pa04","R","Z","def r(src): <<SRC\n    try:\n        raise E(src)\n    except E as t:\n        sink(t) <<SINK"),
("pa05","R","Z","def r(src): <<SRC\n    t = src\n    t += 1\n    sink(t) <<SINK"),
("pa06","N","Z","def r(src): <<SRC\n    for i, v in enumerate(src):\n        sink(i) <<SINK"),
("pa08","R","Z","def r(src, xs): <<SRC\n    t = list(map(lambda q: q + src, xs))\n    sink(t) <<SINK"),
("pa09","N","Z","def r(src, xs): <<SRC\n    t = sorted(xs, key=lambda q: 0 if src else 1)\n    sink(t) <<SINK"),
("pa10","R","Z","def r(src): <<SRC\n    t = (lambda: src)()\n    sink(t) <<SINK"),
("pa11","N","Z","def r(src): <<SRC\n    t = {\"k\": (lambda: src)}\n    sink(t) <<SINK"),
("pa13","N","Z","def r(src, keep): <<SRC\n    t = keep + {\"unused\": src}.get(\"missing\", \"\")\n    sink(t) <<SINK"),
("pa14","R","Z","def r(src): <<SRC\n    t = [src, {\"unused\": src}.get(\"missing\", 0)]\n    sink(t) <<SINK"),
("pa15","R","Z","def r(src): <<SRC\n    class C: a = src\n    sink(C) <<SINK"),
("pa16","N","Z","def r(src): <<SRC\n    import os as t\n    sink(t) <<SINK"),
("pa17","N","Z","def r(src): <<SRC\n    t = src\n    del t\n    sink(0) <<SINK"),
("pa18","R","Z","def r(src): <<SRC\n    def f(t=src): sink(t) <<SINK"),
("pa19","N","Z","def r(src): <<SRC\n    for k, v in {\"a\": src}.items():\n        sink(k) <<SINK"),
("pa20","N","Z","def r(src): <<SRC\n    for a, b in zip([src], [1]):\n        sink(b) <<SINK"),
("pa21","N","Z","def h_pa21(a):\n    return clean()\n\ndef r(src, keep): <<SRC\n    t = h_pa21(keep + src)\n    sink(t) <<SINK"),
("pa23","R","Z","def r(src): <<SRC\n    d = [src]\n    d[0] = clean()\n    sink(d) <<SINK"),
("pa24","N","Z","def r(src): <<SRC\n    t: str\n    t = clean()\n    sink(t) <<SINK"),
("pa25","R","Z","def r(src): <<SRC\n    match src:\n        case [a, b] as t:\n            sink(t) <<SINK"),
("pa26","N","Z","def r(src): <<SRC\n    x = src\n    t = (max([0], key=lambda _: x), (x := \"\"), x)\n    sink(t) <<SINK"),
("pa27","N","Z","def r(src, delta): <<SRC\n    t = src\n    t += delta; src = clean()\n    sink(src) <<SINK"),
]
GO = [
("g01","R","X","func r(src string) { <<SRC\n\tt := wrap(src, 1)\n\tsink(t) <<SINK\n}"),
("g02","R","W","func r(src string) { <<SRC\n\tt := wrap(\n\t\tsrc,\n\t\t1,\n\t)\n\tsink(t) <<SINK\n}"),
("g03","R","X","func r(src string) { <<SRC\n\tt := wrap(src,\n\t\t1)\n\tsink(t) <<SINK\n}"),
("g04a","R","X","func r(src string) { <<SRC\n\tt := src +\n\t\t\"x\"\n\tsink(t) <<SINK\n}"),
("g04b","R","W","func r(src string) { <<SRC\n\tt := \"x\" +\n\t\tsrc\n\tsink(t) <<SINK\n}"),
("g05","R","W","func r(src string, b *B) { <<SRC\n\tt := b.\n\t\tWith(src).\n\t\tBuild()\n\tsink(t) <<SINK\n}"),
("g05x","R","X","func r(src string, b *B) { <<SRC\n\tt := b.With(src).Build()\n\tsink(t) <<SINK\n}"),
("g06","R","W","func r(src string) { <<SRC\n\tt := fmt.Sprintf(\n\t\t\"%s\",\n\t\tsrc,\n\t)\n\tsink(t) <<SINK\n}"),
("g07a","N","P","func r(src string) { <<SRC\n\tt, u := src, 1\n\tuse(t)\n\tsink(u) <<SINK\n}"),
("g07b","R","W","func r(src string) { <<SRC\n\tt, u := pair(\n\t\tsrc,\n\t)\n\tuse(t)\n\tsink(u) <<SINK\n}"),
("g08","R","W","func r(src string) { <<SRC\n\tif t, err := load(\n\t\tsrc,\n\t); err == nil {\n\t\tsink(t) <<SINK\n\t}\n}"),
("g09","R","X","func r(src string) { <<SRC\n\tif t, err := load(src); err == nil {\n\t\tsink(t) <<SINK\n\t}\n}"),
("g10","R","I","func hG10(a string) string {\n\treturn wrap(\n\t\ta,\n\t)\n}\n\nfunc r(src string) { <<SRC\n\tt := hG10(src)\n\tsink(t) <<SINK\n}"),
("g10x","R","I","func hG10x(a string) string {\n\treturn wrap(a)\n}\n\nfunc r(src string) { <<SRC\n\tt := hG10x(src)\n\tsink(t) <<SINK\n}"),
("g11","R","I","func hG11(a string, b int) {\n\tsink(a) <<SINK\n}\n\nfunc r(src string) { <<SRC\n\thG11(\n\t\tsrc,\n\t\t1,\n\t)\n}"),
("g11b","R","I","func hG11b(a string, b int) string {\n\treturn a\n}\n\nfunc r(src string) { <<SRC\n\tt := hG11b(\n\t\tsrc,\n\t\t1,\n\t)\n\tsink(t) <<SINK\n}"),
("g12a","N","D","func r(src string) { <<SRC\n\tt := func() string { return src }\n\tsink(t) <<SINK\n}"),
("g12b","N","D","func r(src string) { <<SRC\n\tt := run(func() {\n\t\tuse(src)\n\t})\n\tsink(t) <<SINK\n}"),
("g13","N","S","func r(src string) { <<SRC\n\ta := wrap(src); t := clean()\n\tuse(a)\n\tsink(t) <<SINK\n}"),
("g14","R","W","func r(src string) { <<SRC\n\tt := &T{\n\t\tName: src,\n\t}\n\tsink(t) <<SINK\n}"),
("g15","R","W","func r(src string) { <<SRC\n\tvar t = wrap(\n\t\tsrc,\n\t)\n\tsink(t) <<SINK\n}"),
("g16","R","W","func r(src string) { <<SRC\n\tt := \"\"\n\tt += wrap(\n\t\tsrc,\n\t)\n\tsink(t) <<SINK\n}"),
("g17","R","W","func r(src string) { <<SRC\n\tfor _, t := range items(\n\t\tsrc,\n\t) {\n\t\tsink(t) <<SINK\n\t}\n}"),
("g17x","R","X","func r(src string) { <<SRC\n\tfor _, t := range items(src) {\n\t\tsink(t) <<SINK\n\t}\n}"),
("g20","N","C","func r(src string) { <<SRC\n\tt := \"\"\n\tif src != \"\" { t = clean() }\n\tsink(t) <<SINK\n}"),
("g22","N","P","func r(src string) { <<SRC\n\tvar a, t = wrap(src), clean()\n\tuse(a)\n\tsink(t) <<SINK\n}"),
("g23","R","W","func r(src string, o *O) { <<SRC\n\to.field =\n\t\tsrc\n\tsink(o.field) <<SINK\n}"),
("g40","N","K","func hG40(a string) string {\n\treturn clean()\n}\n\nfunc r(src string) { <<SRC\n\tt := hG40(src)\n\tsink(t) <<SINK\n}"),
("g41","N","K","func hG41(a string) string {\n\treturn clean()\n}\n\nfunc r(src string) { <<SRC\n\tt := hG41(\n\t\tsrc,\n\t)\n\tsink(t) <<SINK\n}"),
# Addendum rows (DESIGN fold round 1, ADDENDUM-rows.md) and round-2 controls; class Z. Appended so earlier lines stay.
("ga01","N","Z","func r(src string) { <<SRC\n\tfor i := range []string{src} {\n\t\tsink(i) <<SINK\n\t}\n}"),
("ga01v","N","Z","func r(src string) { <<SRC\n\txs := []string{src}\n\tfor i := range xs {\n\t\tsink(i) <<SINK\n\t}\n}"),
("ga03","R","Z","func r(src string) { <<SRC\n\tfor k := range map[string]int{src: 1} {\n\t\tsink(k) <<SINK\n\t}\n}"),
("ga04","R","Z","func r(src string) { <<SRC\n\tfor k, v := range map[string]string{\"a\": src} {\n\t\tsink(v) <<SINK\n\t\tuse(k)\n\t}\n}"),
("ga05","R","Z","func r(src string, ch chan string) { <<SRC\n\tvar r string\n\tselect {\n\tcase r = <-recv(src):\n\t\tsink(r) <<SINK\n\t}\n}"),
("ga06","R","Z","func r(src string, ch chan string) { <<SRC\n\tselect {\n\tcase r := <-recv(src):\n\t\tsink(r) <<SINK\n\t}\n}"),
("ga07","R","Z","func r(src string) { <<SRC\n\tvar v string\n\tfor _, v = range items(src) {\n\t\tsink(v) <<SINK\n\t}\n}"),
("ga08","R","Z","func r(src string) { <<SRC\n\tt := src + any(map[string]string{\"unused\": src}).(map[string]string)[\"missing\"]\n\tsink(t) <<SINK\n}"),
("ga09","N","Z","func r(src string, keep string) { <<SRC\n\tt := keep + any(map[string]string{\"unused\": src}).(map[string]string)[\"missing\"]\n\tsink(t) <<SINK\n}"),
("ga10","R","Z","func r(src string) { <<SRC\n\tt := func() string { return src }()\n\tsink(t) <<SINK\n}"),
("ga12","R","Z","func r(src string) { <<SRC\n\tt := len(src)\n\tt++\n\tsink(t) <<SINK\n}"),
("ga13","N","Z","func r(src string) { <<SRC\n\tconst (\n\t\tc0 = iota + 10\n\t\tc1\n\t)\n\tsink(c1) <<SINK\n}"),
("ga14","N","Z","func r(src string, m map[string]bool) { <<SRC\n\tv, ok := m[src]\n\tsink(ok) <<SINK\n\tuse(v)\n}"),
("ga15","R","Z","func r(src string) { <<SRC\n\tt := apply(func(x string) string { return x + src })\n\tsink(t) <<SINK\n}"),
("ga16","R","Z","func r(src string) { <<SRC\n\td := []string{src}\n\td[1] = clean()\n\tsink(d) <<SINK\n}"),
("ga17","R","Z","func r(src any) { <<SRC\n\tswitch z := src.(type) {\n\tcase string:\n\t\tsink(z) <<SINK\n\t}\n}"),
("ga18","N","Z","func r(src string) { <<SRC\n\tv, ok := <-recv(src)\n\tsink(ok) <<SINK\n\tuse(v)\n}"),
]
JS = [
("j01","R","X","function r(src) { <<SRC\n  const t = wrap(src, 1);\n  sink(t); <<SINK\n}"),
("j02","R","W","function r(src) { <<SRC\n  const t = wrap(\n    src,\n    1,\n  );\n  sink(t); <<SINK\n}"),
("j03","R","X","function r(src) { <<SRC\n  const t = wrap(src,\n    1);\n  sink(t); <<SINK\n}"),
("j04","R","W","function r(src) { <<SRC\n  const t =\n    src + 1;\n  sink(t); <<SINK\n}"),
("j05","R","W","function r(src, base) { <<SRC\n  const t = base\n    .concat(src)\n    .trim();\n  sink(t); <<SINK\n}"),
("j05x","R","X","function r(src, base) { <<SRC\n  const t = base.concat(src).trim();\n  sink(t); <<SINK\n}"),
("j05y","R","X","function r(src) { <<SRC\n  const t = src.trim().toLowerCase();\n  sink(t); <<SINK\n}"),
("j06a","R","W","function r(src) { <<SRC\n  const t = `a\n${src}`;\n  sink(t); <<SINK\n}"),
("j06b","R","W","function r(src) { <<SRC\n  const t = \"a\" +\n    src;\n  sink(t); <<SINK\n}"),
("j07","R","W","function r(src, flag) { <<SRC\n  const t = flag\n    ? src\n    : \"x\";\n  sink(t); <<SINK\n}"),
("j08","R","W","function r(src) { <<SRC\n  let a, t;\n  a = t = wrap(\n    src\n  );\n  sink(t); <<SINK\n}"),
("j09","R","W","function r(src) { <<SRC\n  let t = \"\";\n  t += wrap(\n    src\n  );\n  sink(t); <<SINK\n}"),
("j10a","R","W","function r(src) { <<SRC\n  const { a: t, b: u } = pick(\n    src,\n  );\n  sink(u); <<SINK\n}"),
("j10b","R","W","function r(src) { <<SRC\n  const {\n    a: t,\n  } = pick(src);\n  sink(t); <<SINK\n}"),
("j11","N","P","function r(src) { <<SRC\n  const [t, u] = [src, 1];\n  sink(u); <<SINK\n}"),
("j12a","N","P","function r(src) { <<SRC\n  const a = wrap(src), t = clean();\n  sink(t); <<SINK\n}"),
("j12b","N","X","function r(src) { <<SRC\n  const a = wrap(src),\n    t = clean();\n  sink(t); <<SINK\n}"),
("j13","R","W","function r(src) { <<SRC\n  for (const t of items(\n    src\n  )) {\n    sink(t); <<SINK\n  }\n}"),
("j13x","R","X","function r(src) { <<SRC\n  for (const t of items(src)) {\n    sink(t); <<SINK\n  }\n}"),
("j14","R","I","function hJ14(a) {\n  return wrap(\n    a,\n  );\n}\n\nfunction r(src) { <<SRC\n  const t = hJ14(src);\n  sink(t); <<SINK\n}"),
("j14x","R","I","function hJ14x(a) {\n  return wrap(a);\n}\n\nfunction r(src) { <<SRC\n  const t = hJ14x(src);\n  sink(t); <<SINK\n}"),
("j15","R","I","function hJ15(a, b) {\n  sink(a); <<SINK\n}\n\nfunction r(src) { <<SRC\n  hJ15(\n    src,\n    1,\n  );\n}"),
("j15b","R","I","function hJ15b(a, b) {\n  return a;\n}\n\nfunction r(src) { <<SRC\n  const t = hJ15b(\n    src,\n    1,\n  );\n  sink(t); <<SINK\n}"),
("j16a","N","D","function r(src) { <<SRC\n  const t = () => src;\n  sink(t); <<SINK\n}"),
("j16b","N","D","function r(src) { <<SRC\n  const t = run(() => {\n    use(src);\n  });\n  sink(t); <<SINK\n}"),
("j16c","R","W","function r(src) { <<SRC\n  const t = wrap(\n    src,\n    (v) => v.x,\n  );\n  sink(t); <<SINK\n}"),
("j17","N","S","function r(src) { <<SRC\n  const a = wrap(src); const t = clean();\n  sink(t); <<SINK\n}"),
("j18","N","C","function r(src) { <<SRC\n  let t = 0;\n  if (src) t = clean();\n  sink(t); <<SINK\n}"),
("j19","R","W","function r(src) { <<SRC\n  const t = {\n    k: src,\n  };\n  sink(t); <<SINK\n}"),
("j20","R","W","async function r(src) { <<SRC\n  const t = await wrap(\n    src,\n  );\n  sink(t); <<SINK\n}"),
("j23","R","X","function r(src) { <<SRC\n  const t = src\n    ?? \"x\";\n  sink(t); <<SINK\n}"),
("j24","R","W","function r(src, o) { <<SRC\n  o.field =\n    src;\n  sink(o.field); <<SINK\n}"),
("j40","N","K","function hJ40(a) {\n  return clean();\n}\n\nfunction r(src) { <<SRC\n  const t = hJ40(src);\n  sink(t); <<SINK\n}"),
("j41","N","K","function hJ41(a) {\n  return clean();\n}\n\nfunction r(src) { <<SRC\n  const t = hJ41(\n    src,\n  );\n  sink(t); <<SINK\n}"),
]
TS = [
("t01","R","W","function r(src: string) { <<SRC\n  const t = wrap(\n    src,\n  ) as string;\n  sink(t); <<SINK\n}"),
("t02","R","W","function r(src: string) { <<SRC\n  const t: string =\n    wrap(src);\n  sink(t); <<SINK\n}"),
("t03","N","S","function r(src: string) { <<SRC\n  const a = wrap(src); const t = clean();\n  sink(t); <<SINK\n}"),
]
C = [
("c01","R","X","void r(char *src) { <<SRC\n  char *t = wrap(src, 1);\n  sink(t); <<SINK\n}"),
("c02","R","W","void r(char *src) { <<SRC\n  char *t = wrap(\n      src,\n      1);\n  sink(t); <<SINK\n}"),
("c03","R","W","void r(char *src) { <<SRC\n  char *t =\n      wrap(src, 1);\n  sink(t); <<SINK\n}"),
("c04","N","S","void r(char *src) { <<SRC\n  char *a = wrap(src, 1); char *t = clean();\n  sink(t); <<SINK\n}"),
("c05","N","P","void r(char *src) { <<SRC\n  char *a = wrap(src, 1), *t = clean();\n  sink(t); <<SINK\n}"),
]
JAVA = [
("v01","R","X","  void r(String src) { <<SRC\n    String t = wrap(src, 1);\n    sink(t); <<SINK\n  }"),
("v02","R","W","  void r(String src) { <<SRC\n    String t = wrap(\n        src,\n        1);\n    sink(t); <<SINK\n  }"),
("v03","R","W","  void r(String src) { <<SRC\n    String t =\n        wrap(src, 1);\n    sink(t); <<SINK\n  }"),
("v04","N","S","  void r(String src) { <<SRC\n    String a = wrap(src, 1); String t = clean();\n    sink(t); <<SINK\n  }"),
]
LANGS = {"py":("m.py",PY,"",""),"go":("m.go",GO,"package p\n\n",""),"js":("m.js",JS,"",""),"ts":("m.ts",TS,"",""),
         "c":("m.c",C,"",""),"java":("M.java",JAVA,"class M {\n","}\n")}
def main(out):
    rows=[]
    for lang,(fname,specs,head,tail) in LANGS.items():
        os.makedirs(os.path.join(out,lang),exist_ok=True)
        lines=head.split("\n")[:-1] if head else []
        for rid,truth,cls,text in specs:
            text=text.replace("def r(","def r_%s("%rid).replace("func r(","func r_%s("%rid).replace("function r(","function r_%s("%rid).replace("void r(","void r_%s("%rid)
            src=sink=None
            for ln in text.split("\n"):
                if ln.endswith(" <<SRC"):
                    lines.append(ln[:-6].replace("(src","(p0").replace("*src","*p0")); src=len(lines)+1  # `src` is a fresh local, not a reassigned formal
                    ln={"py":"    src = source()","go":"\tsrc := source()","java":"    String src = source();","c":"  char *src = source();"}.get(lang,"  let src = source();")
                if ln.endswith(" <<SINK"):
                    ln=ln[:-7]; sink=len(lines)+1; lines.append(ln)
                    if lang=="py": lines.append(ln[:len(ln)-len(ln.lstrip())]+"pass")  # the sink is never the function's last line
                    continue
                lines.append(ln)
            lines.append("")
            assert src and sink,(lang,rid)
            rows.append((lang,rid,fname,src,sink,truth,cls))
        if tail: lines+=tail.split("\n")[:-1]
        while lines and lines[-1]=="": lines.pop()  # no blank line at the end of the file
        open(os.path.join(out,lang,fname),"w").write("\n".join(lines)+"\n")
    with open(os.path.join(out,"rows.tsv"),"w") as f:
        f.write("lang\trow\tfile\tsrc_line\tsink_line\ttruth\tclass\n")
        for r in rows: f.write("\t".join(map(str,r))+"\n")
    print(len(rows),"rows")
main(sys.argv[1] if len(sys.argv)>1 else ".")
