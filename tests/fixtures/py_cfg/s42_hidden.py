"""S4.2 rows in a file that names `eval`, `exec` and `locals`: there main withholds `exact` from every import
and `for` target. A certified pair takes the graph's label all the same; a refused one stays withheld."""


def hidden(text, scope):
    exec(text, scope)
    return eval(text, scope), locals()


def ha01(c):
    import math
    if c:
        return math
    return math, c


def ha02(c):
    if c:
        import math as x
    else:
        import cmath as x
    return x


def ha03(c):
    import math as x
    if c:
        x = 1
    return x


def ha04(c):
    from math import pi, tau
    x = pi
    return tau, x, c


def ha05(c):
    import math as x
    f = lambda: x
    return f(), dict(x=c)


def ha06(c):
    import math as x
    y = dict(x=c)
    return y


def ha07(c):
    import math as x
    try:
        x.floor(c)
    finally:
        c = 0
    return x, c


def ha08(c):
    import math as x
    x = c
    return x


def ha09(c, d):
    if c:
        n = c
        if n:
            return True
    elif d:
        f = d
        if f:
            n = d
            if n:
                return True
    return False


def ha10(c, d):
    if c:
        if d:
            x = 1
        else:
            x = 2
        return x
    elif d:
        x = 3
        x = x + 1
        return x
    return 0
