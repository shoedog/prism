"""Rows added with S4.1: branch on a literal, both owner forms of a loop `else`, and a walrus outside the owner's
own time. The last group pins labels that are wrong today; s41_rows.expected.json says which slice changes them."""


def keep(f):
    return f


def lb01(lines, text):
    margin = None
    for line in lines:
        if margin is None:
            margin = line
        elif margin:
            margin = margin[:-1]
        else:
            margin = ""
            break
    if 0 and margin:
        for line in text:
            assert line.startswith(margin), \
                "line = %r, margin = %r" % (line, margin)
    if margin:
        text = margin + text
    return text


def le01(xs, a):
    x = a
    for v in xs:
        x = v
        if v:
            break
    else:
        x = 9
    return x


@keep
def le02(xs, a):
    x = a
    for v in xs:
        x = v
        if v:
            break
    else:
        x = 9
    return x


@keep
def le03(n, a):
    x = a
    while n:
        n = n - 1
        x = n
        if n == 2:
            break
    else:
        x = 9
    return x


def dw01(z):
    p = None
    if any((p := n) for n in z):
        return p
    return 0


def dw02(z):
    p = None
    if [1 for n in z if (p := n)]:
        return p
    return 0


def dw03(z):
    x = 0
    g = ((x := n) for n in z)
    x = 1
    next(g)
    return x


def dw04(x):
    f = lambda: (x := 1)
    y = f()
    return x + y


def dw05(c):
    x = 0
    if c:
        x = 2
    f = lambda: (x := 1)
    return x, f()


def nk01(xs, ys):
    def h():
        for t, u in ys:
            t + u
    for t, u in xs:
        ys = [(u, t)]
    h()
    return t


def wrap(value):
    return lambda function: function


def aw01(c):
    y = 1
    def inner(p: (y := 2)):
        return p
    return y, inner(c)


def aw02(c):
    y = 1
    def inner(p: (c and (y := 2)) = 0):
        return p
    return y, inner(c)


def aw03(c):
    y = z = 1
    def inner(*p: (y := 2), **q: (z := 3)):
        return p, q
    return y, z, inner(c)


def aw04(c):
    y = 1
    def inner(p) -> (y := 2):
        return p
    return y, inner(c)


def aw05(c):
    y = 1

    @wrap(c)
    async def inner(p: (y := 2)):
        return p
    return y


def aw06(c):
    y = 1
    def inner(p: c = 0, *q: y) -> y:
        y = p
        return y
    return y, inner(c)


def ct01(xs, box, key):
    before = key
    result = [key for box[key] in xs]
    return before, result


def ct02(xs, box, key):
    result = [box for (key, box[key]) in xs]
    return result, key


def ct03(xs, box):
    result = [box.x for (_, *box.x) in xs]
    return result


def hd01(a, c):
    if c:
        a = 1

    @wrap(a)
    def inner(v=a, *, w=c):
        return v, w, a, c
    a = 2
    return inner(), a


def as01(text, c):
    bits = 0
    for one in text:
        if one == c:
            i = 1
        else:
            assert False, one  # known limit: a path past it exists only without assertions (-O)
        bits = bits + i
    return bits
