def wa01(a):
    x = 0
    if (x := a):
        y = x
    return x


def wa02(a, c):
    x = 0
    if c and (x := a):
        y = x
    return x


def wa03(xs):
    n = 0
    while (n := len(xs)) > 1:
        xs = xs[1:]
    return n


def wa04(a, c):
    x = 0
    y = (x := a) if c else x
    return x


def wa05(a):
    x = 0
    y = [x := a, x]
    return x


def wa06(a, c):
    x = 0
    z = c or (x := a)
    return x
