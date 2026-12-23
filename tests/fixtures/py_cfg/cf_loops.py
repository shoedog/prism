def lp01(xs):
    t = 0
    for x in xs:
        t = t + x
    return t


def lp02(xs):
    x = None
    for x in xs:
        pass
    return x


def lp03(xs):
    r = 0
    for x in xs:
        if x:
            r = 1
            break
    else:
        r = 2
    return r


def lp04(n):
    i = 0
    while i < n:
        i = i + 1
    return i


def lp05(n):
    i = 0
    r = 0
    while i < n:
        i += 1
        if i == 2:
            r = 1
            break
    else:
        r = 2
    return r


def lp06(xs):
    r = 0
    for x in xs:
        if x:
            continue
        r = x
    return r


def lp07(xs):
    last = None
    for x in xs:
        y = last
        last = x
    return last


def lp08(xs, ys):
    r = 0
    for x in xs:
        r = 1
        for y in ys:
            r = 2
        z = r
    return r


def lp09(xs):
    r = 0
    for x in xs:
        r = 1
        break
    return r


def lp10(xs):
    r = 0
    for x in xs:
        r = x
    else:
        r = 9
    return r


def lp11(n):
    r = 0
    while True:
        r = r + 1
        if r > n:
            break
    return r


def lp12(xs):
    r = 0
    for x in xs:
        r = 1
        return r
    return r


def lp13(xs):
    for i, x in enumerate(xs):
        y = i
    return i


def lp14(n):
    x = 0
    while n:
        x = 1
        n = n - 1
        continue
    return x
