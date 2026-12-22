def p01(a, c, d):
    x = a
    if c:
        x = 1
    elif d:
        x = 2
    return x


def p02(a, c, d):
    x = a
    if c:
        x = 1
    elif d:
        x = 2
    else:
        raise ValueError(a)
    return x


def p03(xs):
    r = None
    for x in xs:
        r = x
        if r:
            break
        r = None
    return r


def p04(f):
    buf = ""
    while True:
        chunk = f(len(buf))
        if not chunk:
            break
        buf += chunk
    return buf


def p05(xs, c):
    r = 0
    for x in xs:
        if x:
            break
    else:
        if c:
            r = 2
    return r


def p06(a, c):
    x = a
    if c:
        x = 1
    else:
        pass
    return x


def p07(a, c, d):
    x = a
    if c:
        x = 1
    elif d:
        x = 2
    x = 3
    return x


def p08(xs):
    r = 0
    for x in xs:
        if x:
            r = 1
        elif x is None:
            break
    else:
        r = 2
    return r


def p09(n):
    i = 0
    while 1:
        i += 1
        if i > n:
            break
    return i


_state = {"n": 0}


def F1(n):
    _state["n"] += 1
    return "ab" if _state["n"] == 1 else ""


def F0(n):
    return ""
