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

