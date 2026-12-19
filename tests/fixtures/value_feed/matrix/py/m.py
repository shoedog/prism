def r_p01(p0):
    src = source()
    t = wrap(src, 1)
    sink(t)
    pass

def r_p02(p0):
    src = source()
    t = wrap(
        src,
        1,
    )
    sink(t)
    pass

def r_p03(p0):
    src = source()
    t = wrap(src,
             1)
    sink(t)
    pass

def r_p04(p0):
    src = source()
    t = (
        src
        + 1
    )
    sink(t)
    pass

def r_p05(p0):
    src = source()
    t = \
        src + 1
    sink(t)
    pass

def r_p06(p0):
    src = source()
    t = (
        src
        .strip()
        .lower()
    )
    sink(t)
    pass

def r_p06x(p0):
    src = source()
    t = src.strip().lower()
    sink(t)
    pass

def r_p07(p0, base):
    src = source()
    t = (base
         .join(src)
         )
    sink(t)
    pass

def r_p08(p0):
    src = source()
    t = ("a"
         + src)
    sink(t)
    pass

def r_p09(p0):
    src = source()
    t = (
        f"a{src}"
        f"b"
    )
    sink(t)
    pass

def r_p10(p0, flag):
    src = source()
    t = (
        src
        if flag
        else 0
    )
    sink(t)
    pass

def r_p11(p0):
    src = source()
    t = u = wrap(
        src
    )
    sink(u)
    pass

def r_p12(p0):
    src = source()
    t = ""
    t += wrap(
        src
    )
    sink(t)
    pass

def r_p13a(p0):
    src = source()
    t, u = (
        src,
        1,
    )
    sink(t)
    pass

def r_p13b(p0):
    src = source()
    t, u = (
        src,
        1,
    )
    sink(u)
    pass

def r_p14(p0):
    src = source()
    t, u = pair(
        src
    )
    sink(u)
    pass

def r_p15(p0):
    src = source()
    t, u = src, 1
    sink(u)
    pass

def r_p16(p0):
    src = source()
    with opener(
        src
    ) as t:
        sink(t)
        pass

def r_p17(p0):
    src = source()
    for t in items(
        src
    ):
        sink(t)
        pass

def r_p17x(p0):
    src = source()
    for t in items(src):
        sink(t)
        pass

def r_p18(p0):
    src = source()
    if (t := wrap(
        src
    )):
        sink(t)
        pass

def h_p19(a):
    return wrap(
        a
    )

def r_p19(p0):
    src = source()
    t = h_p19(src)
    sink(t)
    pass

def h_p19x(a):
    return wrap(a)

def r_p19x(p0):
    src = source()
    t = h_p19x(src)
    sink(t)
    pass

def h_p21(a, b):
    sink(a)
    pass

def r_p21(p0):
    src = source()
    h_p21(
        src,
        1,
    )

def h_p21b(a, b):
    return a

def r_p21b(p0):
    src = source()
    t = h_p21b(
        src,
        1,
    )
    sink(t)
    pass

def r_p22a(p0):
    src = source()
    t = lambda: src
    sink(t)
    pass

def r_p22b(p0):
    src = source()
    t = make(
        lambda: src,
        1,
    )
    sink(t)
    pass

def r_p22c(p0):
    src = source()
    t = wrap(
        src,
        key=lambda v: v.x,
    )
    sink(t)
    pass

def r_p23a(p0):
    src = source()
    t = [
        g(q)
        for q in src
    ]
    sink(t)
    pass

def r_p23b(p0):
    src = source()
    q = src
    t = [q for q in clean()]
    sink(t)
    pass

def r_p24(p0):
    src = source()
    a = wrap(src); t = clean()
    sink(t)
    pass

def r_p25(p0):
    src = source()
    t = 0
    if src: t = clean()
    sink(t)
    pass

def r_p27(p0):
    src = source()
    t = {
        "k": src,
    }
    sink(t)
    pass

def r_p28(p0):
    src = source()
    t = wrap(
        a=src,
    )
    sink(t)
    pass

def r_p34(p0):
    src = source()
    t = "a %s" % (
        src,
    )
    sink(t)
    pass

def r_p36(p0):
    src = source()
    a = wrap(
        src
    ); t = clean()
    sink(t)
    pass

def r_p37(p0, d):
    src = source()
    d[
        "k"
    ] = src
    sink(d)
    pass

def r_p38(p0):
    src = source()
    t: str = wrap(
        src,
    )
    sink(t)
    pass

async def r_p39(p0):
    src = source()
    t = await wrap(
        src,
    )
    sink(t)
    pass

def h_p40(a):
    return clean()

def r_p40(p0):
    src = source()
    t = h_p40(src)
    sink(t)
    pass

def h_p41(a):
    return clean()

def r_p41(p0):
    src = source()
    t = h_p41(
        src,
    )
    sink(t)
    pass

def r_p42(p0):
    src = source()
    d = {}
    d[src] = 1
    sink(d)
    pass

def r_p43(p0):
    src = source()
    with opener(src) as a, opener(clean()) as t:
        sink(t)
        pass

def r_p44( src, other):
    src = source()
    sink(other)
    pass

def r_pa01(p0):
    src = source()
    t = (u := src)
    sink(t)
    pass

def r_pa01u(p0):
    src = source()
    t = (u := src)
    sink(u)
    pass

def r_pa02(p0):
    src = source()
    @decorate(src)
    def f(): pass
    sink(f)
    pass

def r_pa02b(p0):
    src = source()
    @decorate(
        src)
    def f(): pass
    sink(f)
    pass

def r_pa04(p0):
    src = source()
    try:
        raise E(src)
    except E as t:
        sink(t)
        pass

def r_pa05(p0):
    src = source()
    t = src
    t += 1
    sink(t)
    pass

def r_pa06(p0):
    src = source()
    for i, v in enumerate(src):
        sink(i)
        pass

def r_pa08(p0, xs):
    src = source()
    t = list(map(lambda q: q + src, xs))
    sink(t)
    pass

def r_pa09(p0, xs):
    src = source()
    t = sorted(xs, key=lambda q: 0 if src else 1)
    sink(t)
    pass

def r_pa10(p0):
    src = source()
    t = (lambda: src)()
    sink(t)
    pass

def r_pa11(p0):
    src = source()
    t = {"k": (lambda: src)}
    sink(t)
    pass

def r_pa13(p0, keep):
    src = source()
    t = keep + {"unused": src}.get("missing", "")
    sink(t)
    pass

def r_pa14(p0):
    src = source()
    t = [src, {"unused": src}.get("missing", 0)]
    sink(t)
    pass

def r_pa15(p0):
    src = source()
    class C: a = src
    sink(C)
    pass

def r_pa16(p0):
    src = source()
    import os as t
    sink(t)
    pass

def r_pa17(p0):
    src = source()
    t = src
    del t
    sink(0)
    pass

def r_pa18(p0):
    src = source()
    def f(t=src): sink(t)
    pass

def r_pa19(p0):
    src = source()
    for k, v in {"a": src}.items():
        sink(k)
        pass

def r_pa20(p0):
    src = source()
    for a, b in zip([src], [1]):
        sink(b)
        pass

def h_pa21(a):
    return clean()

def r_pa21(p0, keep):
    src = source()
    t = h_pa21(keep + src)
    sink(t)
    pass

def r_pa23(p0):
    src = source()
    d = [src]
    d[0] = clean()
    sink(d)
    pass

def r_pa24(p0):
    src = source()
    t: str
    t = clean()
    sink(t)
    pass

def r_pa25(p0):
    src = source()
    match src:
        case [a, b] as t:
            sink(t)
            pass

def r_pa26(p0):
    src = source()
    x = src
    t = (max([0], key=lambda _: x), (x := ""), x)
    sink(t)
    pass

def r_pa27(p0, delta):
    src = source()
    t = src
    t += delta; src = clean()
    sink(src)
    pass

