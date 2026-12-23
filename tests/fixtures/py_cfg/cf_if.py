def if01(a, c):
    x = a
    if c:
        x = 1
    return x


def if02(a, c):
    if c:
        x = 1
    else:
        x = 2
    return x


def if03(a, c, d):
    x = a
    if c:
        x = 1
    elif d:
        x = 2
    else:
        y = x
    return x


def if04(a, c):
    x = a
    if c: x = 1
    return x


def if05(a, c):
    x = a
    x = 1 if c else x
    return x


def if06(a, c, d):
    x = a
    if c:
        if d:
            x = 1
        else:
            x = 2
    return x


def if07(a, c):
    x = a
    if c:
        x = 1
        return x
    x = 2
    return x


def if08(a, c):
    x = a
    if c:
        return 0
    else:
        x = 3
    return x


def if09(a, c):
    x = a
    if not c:
        raise ValueError(x)
    x = 4
    return x


def if10(a, c, d):
    x = a
    if c and d:
        x = 1
    y = x
    x = 5
    return x + y


def if11(a, c):
    x = a
    if c:
        pass
    else:
        x = 1
    y = x
    return y


def if12(a, c):
    x = a
    if c:
        x = 1
    else:
        x = 2
    y = x
    return y
