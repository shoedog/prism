"""S4.3 rows in a file that names `eval`, `exec` and `locals`: there main withholds `exact` from every `for`
target and import. The target of a certified loop is not withheld."""


def hidden(text):
    scope = locals()
    exec(text, {}, scope)
    return eval(text, {}, scope)


def hb01(xs):
    n = 0
    for x in xs:
        n = n + x
    return x, n


def hb02(xs):
    x = 0
    for x in xs:
        if x == 2:
            break
    else:
        x = 9
    return x


def hb03(xs):
    for x in xs:
        import math
        x = math.floor(x)
    return x, math


def hb04(xs):
    out = []
    for x in xs:
        out.append(lambda: x)
    return [f() for f in out]


def hb05(xs):
    for x in xs:
        try:
            x = x + 1
        except TypeError:
            pass
    return x


def hb06(rows):
    for a, b in rows:
        if a:
            continue
        a = b
    return a


def hb07(one, many):
    if one:
        value = one - 1
        if value:
            return value
    else:
        for name in many:
            value = name - 1
            if value:
                return value
    return None
