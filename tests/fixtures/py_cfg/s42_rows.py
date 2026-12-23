"""S4.2 rows: labels that the graph of a certified function without a loop decides."""


def wrap(value):
    return lambda function: function


def ma01(c):
    if c == 0:
        x = 0
    elif c == 1:
        x = 1
    else:
        x = 2
    return x


def ma02(c):
    x = 0
    if c:
        import math as x
    else:
        x = 1
    return x


def ma03(c):
    import math as x
    import cmath as x
    return x, c


def ma04(c):
    x = 0
    if c:
        return x
    x = 1
    return x


def ma05(c):
    x = 0
    if c:
        raise KeyError(x)
        x = 1
    return x


def ma06(c):
    x = 0
    if c:
        return 1
    else:
        x = 1
        return x
    return x


def ma07(c):
    x = 0
    pass
    if (c and
            x):
        x = 2
    else:
        pass
    return x


@wrap(1)
def ma08(c, x):
    if c:
        pass
    elif x:
        x = 1
    return x


def ma09(c):
    import math

    def inner(v=math):
        return v

    @wrap(c)
    def other(w=inner):
        return w, c
    return inner, other


def ma10(c):
    def inner(x):
        y = 0
        if x:
            y = 1
        elif c:
            y = 2
        return y
    return inner(c), inner(1 - c)


def ma11(c):
    x = c
    x = (x +
         1)
    return x


def ma12(c):
    x = 0
    assert c
    if c > 1:
        x = 1
        assert False
    return x


def ka01(c):
    x = 0
    if c:
        x = 1
    f = lambda: x
    return f(), [x for x in (1, 2)], (x for _ in (1,))


def ka02(c):
    x = 0
    with wrap(c) as x:
        x = 1
    return x


def ka03(c):
    x = 0
    if c:
        g = (x := n for n in (1, 2))
        x = 1
        list(g)
    return x


def ka04(c):
    x = [n for n in (1, 2) if (y := n)]
    y = 0
    if c:
        y = 1
    return x, y


def ka05(c):
    x = 0
    for y in c:
        x = y
    return x


def ma13(x=None):
    if x is None:
        from math import pi as x
    else:
        assert x > 1
    return x


def ma14(c):
    if c == 0:
        x = [0]
    elif c == 1:
        x = [1]
    else:
        x = [2]
        x[0] = c
    return x


def ma15(c, d):
    if c:
        x = 1
        if d:
            return x
    elif d:
        x = 2
        x = x + d
        return x
    return c


def ma16(c, d):
    y = 0
    if c:
        def inner(v=d):
            return v
        d = 1
        y = inner
    elif d:
        @wrap(y)
        def inner(v=c):
            return v
        y = inner(1)
    return y, d


def ma17(c, d, e):
    if c:
        if d:
            x = 1
        else:
            x = 2
    elif d:
        e = c
        if e:
            x = 3
        else:
            x = 4
            if d > 1:
                x = x + 1
            elif d < 0:
                x = x - 1
    else:
        x = 5
    return x


def ma18(c, d, e):
    x = 0
    if c:
        if d:
            x = 1
        else:
            x = 2
        return x
    elif d:
        x = 3
        return x
    elif e:
        x = 4
        return x
    return 0


def ma19(c):
    x = c
    if True:
        x = 1
    return x


def ma20(c):
    x = c
    if c:
        x = 1
    elif (0.5):
        import math as x
    return x


def ma21(c):
    x = c
    if "a" "b":
        x = 1
    elif None:
        x = 2
    return x


def ma22(c):
    x = c
    if c is None:
        x = 1
    elif not c == "a":
        x = 2
    return x


def ma23(c):
    if c:
        import math as x
        assert True, x
    return c


def ma24(c):
    x = 0
    if c:
        x = 1
    assert 1, x
    return c


def ma25(c):
    if c:
        import math as x
        assert (("text")), x
    return c


def ma26(c):
    if c:
        import math as x
        assert False, x
    return c


def ma27(c):
    if c:
        import math as x
        assert 0, x
    return c


def ma28(c):
    if c:
        import math as x
        assert True
        c = x
    return c


def ma29(c):
    if c:
        import math as x
        assert not c, x
    return c
