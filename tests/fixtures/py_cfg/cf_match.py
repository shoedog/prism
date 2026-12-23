class Pt:
    __match_args__ = ("x", "y")

    def __init__(self, x, y):
        self.x = x
        self.y = y


def ma01(v):
    x = 0
    match v:
        case 1:
            x = 1
        case 2:
            x = 2
    return x


def ma02(v):
    x = 0
    match v:
        case [x, y]:
            z = x
        case _:
            z = x
    return x


def ma03(v):
    x = 0
    match v:
        case 1:
            x = 1
        case _:
            x = 2
    return x


def ma04(v):
    n = 0
    match v:
        case int(n) if n > 5:
            r = n
        case _:
            r = n
    return r


def ma05(v):
    x = 0
    match v:
        case Pt(x=0, y=y):
            r = y
        case Pt(x=x, y=0):
            r = x
        case {"k": x}:
            r = x
        case _:
            r = x
    return r


def ma06(v):
    x = 0
    match v:
        case [1, *rest]:
            x = rest
        case (2 | 3) as x:
            pass
    return x


def ma07(v):
    x = 0
    match v:
        case 1:
            x = 1
            return x
        case 2:
            pass
    return x


P00 = Pt(0, 0)
P10 = Pt(1, 0)
P11 = Pt(1, 1)
