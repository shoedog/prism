"""S4.4 rows: which `killed` labels a refused owner may keep (the certified run of statements before the read)."""


def boom(c):
    if c:
        raise KeyError("b")
    return c


class Quiet:
    def __enter__(self):
        return self

    def __exit__(self, *a):
        return True


def sa01(c, flag):
    x = 0
    try:
        boom(c)
    except KeyError:
        pass
    if flag:
        x = 1
    else:
        x = 2
    return x


def sa02(v, flag):
    x = 0
    match v:
        case 1:
            pass
    if flag:
        x = 1
    elif v:
        x = 2
    else:
        return 0
    return x


def sa03(c, flag):
    x = 0
    with Quiet():
        if flag:
            x = 1
        else:
            x = 2
        y = x
        boom(c)
    return y


def sa04(c, flag):
    x = 0
    with Quiet():
        boom(c)
    if flag:
        x = 1
    return x


def sa05(c, flag):
    x = 0
    try:
        if flag:
            x = 1
        else:
            x = 2
        boom(c)
    except KeyError:
        return x
    return 9


def sa06(c, flag):
    x = 0
    try:
        x = boom(c)
        if flag:
            x = 5
    except KeyError:
        pass
    return x


def sa07(n, c):
    x = 0
    r = 0
    while n:
        n = n - 1
        with Quiet():
            if c:
                r = x
                x = 1
            else:
                x = 2
            r = r + x
    return r


def sa08(xs, c):
    x = 0
    with Quiet():
        boom(c)
    for x in xs:
        c = x
    return x


def sa09(c, flag):
    x = 0
    with Quiet():
        x = boom(c)
    if flag:
        x = 1
    else:
        x = 2
    with Quiet():
        boom(c)
        y = x
        return y
    return x
