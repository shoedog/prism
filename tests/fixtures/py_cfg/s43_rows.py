"""S4.3 rows: labels that the graph of a certified function with a loop decides."""


def na01(xs, c):
    last = None
    for x in xs:
        if x > c:
            last = x
        elif last:
            c = last
        else:
            c = 1
    return last, c


def na02(xs):
    prev = 0
    out = []
    for x in xs:
        out.append(prev)
        prev = x
    return out


def na03(xs):
    x = 0
    for x in xs:
        if x == 2:
            break
    else:
        x = 9
    return x


def na04(xs):
    n = 0
    for x in xs:
        if x == 1:
            continue
        n = x
        if n > 2:
            continue
        n = n + 1
    return n


def na05(n):
    while True:
        k = n
        n = n - 1
        if n < 0:
            break
    else:
        k = 7
    return k


def na06(n):
    k = 0
    while n:
        k = 1
        return k
    return k


def na07(rows):
    found = None
    for row in rows:
        for cell in row:
            if cell == 3:
                found = cell
                break
        else:
            continue
        break
    return found


def na08(rows):
    total = 0
    for a, (b, *c) in rows:
        total = total + a
    for a in c:
        total = total + b
    return total, a


def wrap(value):
    return lambda function: function


@wrap(1)
def na09(xs, seed):
    for x in xs:
        seed = seed + x
    return seed


def na10(xs):
    calls = []
    for x in xs:
        y = x + 1
        def call(a=x, *, b=y):
            return a + b
        calls.append(call)
    return [call() for call in calls]


def na11(xs):
    def inner(ys):
        z = 0
        for y in ys:
            if y:
                z = y
        return z
    return inner(xs)


def na12(xs):
    def inner():
        for t, u in xs:
            t + u
        return 1
    for t, u in xs:
        inner()
    return t


def na13(xs):
    for x in xs:
        for x in range(x):
            y = x
    return x


def na14(x):
    for x in x:
        x = x + 1
    return x


def na15(c, xs):
    if c:
        for x in xs:
            y = x
            if y:
                return y
    elif xs:
        y = 2
        z = y
        return z
    return 0


def na16(n):
    step = 1
    while n > step:
        if n % 2:
            step = 2
            n = n - step
        else:
            n = n - 1
            step = 3
    else:
        n = step
    return n


def na17(one, many):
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


@wrap(2)
def na18(c, x, xs):
    if c:
        y = x
    elif xs:
        for x in xs:
            y = x
            if y > 2:
                return y
    else:
        x = 3
    return x


def na19(xs):
    out = [0]

    @wrap(out)
    def inner(ys, z=out):
        last = 0
        for y in ys:
            if y == 1:
                last = y
            else:
                last = last + y
        return last
    return inner(xs)


def kb01(xs):
    fs = []
    x = 0
    for x in xs:
        fs.append(lambda: x)
    return [f() for f in fs]


def kb02(xs):
    x = 0
    for y in xs:
        x = y
        z = [x for x in xs]
    return x, z


def kb03(xs):
    x = 0
    for y in xs:
        try:
            x = 1 // y
        except ZeroDivisionError:
            x = 5
    return x


def kb04(n):
    x = 0
    while (x := n):
        n = n - 1
    return x


def kb06(xs, box):
    for box.item in xs:
        box.item + 1
    return box.item


def kb07(xs):
    x = 0
    for x in xs: x + 1
    return x


def kc01(c):
    import math as x
    while 0:
        c = x
    return c


def kc02(c):
    import math as x
    while False:
        c = x
    else:
        c = 1
    return c


def kc03(c):
    import math as x
    while None:
        c = x
    return c


def kc04(c):
    import math as x
    while "a":
        c = c - 1
        if c < 0:
            return c
    return x


def kc05(c):
    import math as x
    while 1:
        c = c - 1
        if c < 0:
            break
    return x


def kc06(c):
    import math as x
    while True:
        c = x
        break
    return c


def kc07(c):
    import math as x
    while not c:
        c = x
    return c


def kd01(c):
    import math as x
    while ():
        c = x
    return c


def kd02(c):
    import math as x
    while (1,):
        c = c - 1
        if c < 0:
            return c
    return x


def kd03(c):
    import math as x
    while -1:
        c = c - 1
        if c < 0:
            return c
    return x


def kd04(c):
    import math as x
    while 1 - 1:
        c = x
    return c


def kd05(c):
    import math as x
    while not True:
        c = x
    return c


def kd06(c):
    import math as x
    while 0 and c:
        c = x
    return c


def kd07(c):
    import math as x
    if c or True:
        return c
    return x


def kd08(c):
    import math as x
    if c:
        c = 1
    elif (0 and c):
        c = x
    return c


def kd09(c):
    import math as x
    c = c + 1
    return x if 0 else c


def kd10(c):
    import math as x
    assert 1 + 1, x
    return c


def kd11(c, d):
    import math as x
    while c and d:
        c = c - 1
        d = x
    return d


def kd12(c):
    import math as x
    while c == 1:
        c = x
    return c


def kd13(c):
    import math as x
    c = c + 1
    return x if c else c


def ke01(c, d, x):
    while c:
        x = x + 1
        if d == 1:
            x = 1
        elif d == 2:
            x = 2
        x = 3
        c = c - 1
    return x


def ke02(items, v):
    while items:
        if items.pop():
            v = [v]
            return v
        v = 1
        v = 2


def ke03(c, x):
    while c:
        x = x + 1
        with open("/dev/null"):
            x = 1
        x = 2
        c = c - 1
    return x


def ke04(c, x):
    while c > 0:
        x = x + 1
        x = c
        if c == 2:
            x = 5
            return x
        x = 6
        c = c - 1
    return c


def ke05(c, x):
    try:
        x = int(x)
    except ValueError:
        return None
    x = c
    if c:
        x = x + 1
    return x
