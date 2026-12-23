"""S4 rows whose owner is meant to be refused, or that pin a known limit of the model."""


def boom(c):
    if c:
        raise KeyError("b")
    return 0


class Quiet:
    def __enter__(self):
        return self

    def __exit__(self, *a):
        return True


def xa01(c):
    x = 0
    try:
        x = boom(c)
    except KeyError:
        pass
    return x


def xa02(c, d):
    x = 0
    if d:
        with Quiet():
            x = boom(c)
    elif c:
        y = x
    return x


def xa03(v):
    x = 0
    match v:
        case 1:
            x = 1
        case _:
            pass
    return x


def xa04(k):
    x = 0
    try:
        if k:
            raise ExceptionGroup("g", [ValueError(), TypeError()][: k])
    except* ValueError:
        x = 1
    except* TypeError:
        x = 2
    return x


def xa05(c):
    x = 0
    try:
        boom(c)
    except KeyError:
        x = 1
    finally:
        y = x
    return x


def xb01(a, c):
    x = a
    if (x := c):
        y = x
    return x


def xb02(a, c, d):
    x = a
    if c and (x := d):
        y = 1
    return x


def xb03(a, xs):
    x = a
    y = [(x := v) for v in xs]
    return x


def xc01(a, c):
    x = a
    if c: x = 1
    return x


def xc02(a, c):
    x = a; y = x; x = c
    return x + y


def xc03(a, c, d):
    x = a
    if (c and
            d): x = 1
    return x


def xc04(a): return a


def xd01(a, c):
    x = a
    if c:
        class K:
            x = 1
            y = x
        x = K
    elif a:
        x = 2
    return x


def xe01(a, c):
    x = a
    if c:
        del x
        x = 2
    elif a:
        x = 3
    return x


def xe02(a, c):
    x = a
    y = x
    del x
    if c:
        return y
    elif a:
        y = 1
    return y


def xf01(a, c):
    x = a

    def put():
        nonlocal x
        x = 5

    if c:
        x = 1
        put()
    elif a:
        put()
    return x


G = 0


def xg01(c, d):
    global G
    G = 1
    if c:
        G = 2
    elif d:
        d = G
    return G


def xh01(a):
    x = a
    if False:
        x = 1
    return x


def xh02(a):
    x = a
    for _ in ():
        x = 1
    return x


def xh03(a, c):
    x = a
    if c:
        x = 1
    else:
        assert False, "never"  # known limit: a path past it exists only without assertions (-O)
    return x


def xh04(a):
    x = a
    while not a:
        x = 1
        a = x
    else:
        x = 2
    return x


def xh05(a):
    x = a
    while a or True:
        x = 1
        break
    return x


def xi01(a, c):
    if c:
        return a
        y = 1
        z = y
    x = a
    return x


def xj01(x, c):
    if c:
        x = 1
    f = lambda v=(x := 5): v
    return x, f


def xj02(x, c):
    if c:
        x = 1

    def g(v=(x := 5)):
        return v
    return x, g


def xj03(x, c):
    if c:
        x = 1
    n = sum((x := v) for v in (1, 2))
    return x, n


def xj04(x, c):
    def g():
        def h():
            nonlocal x
            x = 5
        h()
    if c:
        g()
    return x


def xj05(o, c):
    if c:
        del o.f
    return o


def xj06(x):
    def inner(c):
        nonlocal x
        if c:
            x = 1
        return x
    return inner(x)
