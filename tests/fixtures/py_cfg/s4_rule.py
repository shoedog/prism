"""S4 rows whose owner is meant to be certified (one function per rule)."""


def ra01(a, c, d):
    x = a
    if c:
        x = 1
    elif d:
        x = 2
    return x


def ra02(a, c, d, e):
    x = a
    if c:
        x = 1
    elif d:
        x = 2
    elif e:
        x = 3
    return x


def ra03(a, c, d):
    x = a
    if c:
        x = 1
    elif d:
        x = 2
    else:
        x = 3
    return x


def ra04(a, c):
    x = a
    if c:
        x = 0
    elif x:
        return 1
    return x


def ra05(op, c, d):
    r = 0
    if op == 1:
        r = 1
        if c:
            r = 2
    elif op == 2:
        d = r
    return d


def ra06(a, c, d):
    x = a
    if c:
        x = 1
        if d:
            y = x
    else:
        y = x
    return x


def ra07(a, c):
    """doc"""
    x = a
    if c:
        "string"
    else:
        ...
    return x


def ra08(a, c, d):
    x = a
    if c:
        return x
    elif d:
        x = 2
    else:
        x = 3
    return x


def ra09(a, c):
    x = a
    if c:
        return 0
    else:
        return x
    x = 4
    return x


def ra10(a, c):
    x = a
    if c:
        x = 1
    else: x = 2
    return x


def ra11(a, c, d):
    x = a
    if (
        c
        and d
    ):
        x = 1
    return x


def ra12(a, c):
    x = a
    if c:
        if a:
            x = 1
        else:
            x = 2
    else:
        x = 3
    return x


def rb01(n, m):
    x = 0
    while n:
        n = n - 1
        while m:
            m = m - 1
            x = 1
            if m == 1:
                break
        else:
            x = 2
            continue
        y = x
        x = 3
    return x


def rb02(n):
    x = 0
    while True:
        x = x + 1
        if x > n:
            break
        x = x + 2
    return x


def rb03(n):
    x = 0
    while 1:
        if n:
            x = 1
            break
        n = n + 1
    return x


def rb04(xs):
    x = 0
    for x in xs:
        y = x
    return x


def rb05(xs, c):
    x = 0
    if c:
        for v in xs:
            x = v
    else:
        y = x
    return x


def rb06(xs):
    r = 0
    for v in xs:
        if v:
            r = v
    return r


def rb07(xs):
    r = 0
    for v in xs:
        r = v
        if v > 1:
            break
    else:
        r = 9
    return r


def rb08(xs):
    r = 0
    for v in xs:
        if v == 1:
            continue
        elif v == 2:
            break
        r = v
    return r


def rb09(xs):
    ys = xs
    for v in ys:
        ys = v
    return ys


def rb10(n):
    k = n
    while k > 0:
        k = k - 1
    return k


def rb11(xs, ys):
    r = 0
    for x in xs:
        for y in ys:
            if y:
                break
            r = y
        else:
            break
        r = x
    return r


def rb12(xs):
    for x in xs:
        return x
    return 0


def rb13(xs):
    x = 0
    for a, (x, b) in xs:
        y = x
    return x


class Items:
    def __init__(self, vals):
        self.vals = list(vals)

    def __aiter__(self):
        return self

    async def __anext__(self):
        if not self.vals:
            raise StopAsyncIteration
        return self.vals.pop(0)


def run(coro):
    try:
        while True:
            coro.send(None)
    except StopIteration as stop:
        return stop.value


async def rb14(xs):
    x = 0
    async for x in xs:
        if x > 1:
            break
    else:
        x = 7
    return x


def drive_rb14(vals):
    return run(rb14(Items(vals)))


def rc01(a):
    pass
    return a


def rc02(a, c):
    m = a
    if c:
        import json as m
    return m


def rc03(a, c):
    x = a
    if c:
        def g(b=x):
            return b
        x = g
    return x


def rc04(a, c):
    g = a
    if c:
        def g():
            return 1
    else:
        x = g
    return g


def rc05(a, d):
    x = a
    assert x, d
    del d["k"]
    x = d
    return x


def rc06(a, c):
    x = a
    yield x
    if c:
        x = yield x
    yield x


def drive_rc06(a, c):
    return list(rc06(a, c))


async def rc07(a, xs):
    x = a
    if x:
        x = await xs.__anext__()
    return x


def drive_rc07(a):
    return run(rc07(a, Items([5])))


def deco(f):
    return f


@deco
def rd01(a, c):
    x = a
    if c:
        x = 1
    elif a:
        x = 2
    return x


def rd02(
    a,
    c,
):
    if c:
        a = 1
    elif a:
        c = a
    return a


def rd03(a, c):
    x = a
    if c:
        def inner(p):
            q = p
            if p:
                q = 1
            elif q is None:
                q = 2
            return q
        x = inner(a)
    return x


def rd04(o, c, d):
    o.f = 0
    if c:
        o.f = 1
    elif d:
        o.g = 2
    return o.f


def rd05(a, c):
    t = [x for x in a]
    x = 1
    if c:
        x = 2
    elif t:
        pass
    return x


class Ob:
    f = 0


OB = Ob()
