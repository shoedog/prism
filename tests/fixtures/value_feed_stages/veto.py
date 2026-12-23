def ident(v):
    return v


def take(p):
    s = ident(p)
    return p


def entry():
    t = acquire()  # seed
    a = ident(t)
    b = ident(t)
    relay(t)
    d1 = t
    d2 = d1
    d3 = d2
    d4 = d3
    result = take(d4)
    use(a)
    use(b)
    use(result)  # ordinary


def relay(q):
    w = (
        q
    )
    clean = ident(w)
    q1 = q
    j = clean or q1
    take(j)


def other():
    x = take('x')
    use(x)
