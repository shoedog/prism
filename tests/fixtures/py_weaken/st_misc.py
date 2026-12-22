import os


def mi01(a):
    x = a
    x += 1
    return x


def mi02(a):
    x = a
    del x
    x = 2
    return x


def mi03(a, c):
    x = a
    if c:
        del x
        x = 1
    return x


def mi04(a, b):
    a, b = b, a
    return a + b


def mi05(a):
    x = y = a
    x = y + 1
    return x


def mi06(a):
    x = a; x = 2
    return x


def mi07(a):
    x = a; y = x; x = 3
    return x + y


def mi08(a):
    x = (
        a
    )
    y = [
        x,
        x,
    ]
    return y


def mi09(a):
    first, *rest = a
    first = rest
    return first


def mi10(a):
    x = a
    x = x
    return x


def mi11(a):
    x = a
    x: int = 2
    x: int
    return x


def mi12(a):
    import json
    json = a
    return json


def mi13(a):
    x = a
    x = [x, x := 2, x]
    return x


def mi14(a):
    x = a
    def x():
        return 1
    return x


def mi15(a):
    x = a
    class x:
        pass
    return x


def mi16(a):
    x = a
    for x in a:
        pass
    else:
        x = 0
    return x


def mi17(a, c):
    x = a
    assert c, x
    x = 2
    return x


def mi18(a):
    x = a
    x[0] = 1
    y = x
    x.f = 2
    return x


def mi19(a):
    x = a
    x = f(x)
    return x


def f(v):
    return v


def mi20(a):
    d = {}
    d["k"] = a
    d = {}
    return d


def mi21(a):
    x = a
    (x) = 1
    [x] = [2]
    return x


def mi22(a):
    x = a
    try:
        import os as x
    except ImportError:
        pass
    return x


class Box(list):
    pass


BOX = Box([0])
