def r_e01(self):
    src = source()
    self.out = wrap(
        src,
    )
    sink(self.out)

def r_e02(req):
    req.body = source()
    t = wrap(
        req.body,
    )
    sink(t)

def r_e03(p0):
    src = source()
    t = "a %s" % (
        src
    )
    sink(t)

def r_e04(p0):
    src = source()
    t = outer(
        1,
        inner(1, key=src),
    )
    sink(t)

def r_e06(p0):
    src = source()
    t = f"""
        select {src}
    """
    sink(t)

def r_e07(p0, flag):
    src = source()
    t = flag and (
        src
    )
    sink(t)

def r_e08(p0):
    src = source()
    t = wrap(
        src,
    )
    u = t + "x"
    v = wrap(
        # a comment is no operand
        u,
    )  # and none after the statement
    sink(v)

def r_e09(p0):
    def inner(p1):
        src = source()
        t = wrap(
            src,
        )
        sink(t)
    return inner

def r_e10(p0, xs):
    acc = ""
    for x in xs:
        sink(acc)
        src = source()
        acc = wrap(
            acc,
            src,
        )

def r_e12(p0, flag):
    src = source()
    t = (
        # a comment before the arm
        src
        # and one before the test
        if flag else 0
    )
    sink(t)

def r_x02(p0):
    src = source()
    t = pick(
        max([0], key=lambda _: src), (src := ""), src,
    )
    sink(t)

def r_x03(p0):
    src = source()
    x = clean()
    t = x + "?"; x = (
        src + "!")
    sink(t)

def r_x04(p0):
    src = source()
    t = wrap(
        1 if src else 0,
    )
    sink(t)

def r_x05(p0):
    src = source()
    t = (
        src
        or 0
    )
    sink(t)

def r_x06(p0, xs):
    src = source()
    t = wrap(
        [q for q in xs if src],
    )
    sink(t)

def r_x07(p0):
    src = source()
    t = wrap(
        lambda src: src, 1,
    )
    sink(t)

def r_x08(p0):
    src = source()
    t = wrap(
        other(lambda src: src), src,
    )
    sink(t)

def r_x09(p0):
    src = source()
    t = len(
        src
    )
    sink(t)

def r_x11(p0):
    src = source()
    class C:
        t = wrap(
            src,
        )
    sink(t)

def r_x12(p0):
    src = source()
    t = wrap(
        src(1),
    )
    sink(t)

def r_x13(p0, table):
    src = source()
    t = wrap(
        table[src],
    )
    sink(t)

def r_x14(p0):
    src = source()
    t = wrap(
        src.strip(),
    )
    sink(t)

def r_x15(p0):
    src = source()
    t = wrap(
        src.name,
    )
    sink(t)

def r_x16(p0):
    src = source()
    t = wrap(
        *src,
    )
    sink(t)

def r_x17(p0, d):
    src = source()
    d["k"] = wrap(
        src,
    )
    sink(d)

def r_x19(p0, flag):
    src = source()
    t = ""
    if flag: t = wrap(
        src,
    )
    sink(t)

def r_x20(p0):
    src = source()
    t = wrap(
        1 == src,
        not src,
    )
    sink(t)

def r_x21(p0):
    src = source()
    t = wrap(lambda: t,
        src,
    )
    sink(t)

def r_x22(p0):
    src = source()
    t = f"{0:{
        src}}"
    sink(t)
