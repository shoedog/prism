def ident(v):
    return v


def entry():
    t = acquire()  # seed
    a = ident(t)
    b = ident(t)
    relay(t)
    w = (
        t
    )
    last(w)  # added
    use(a)
    use(b)


def relay(q):
    last(q)


def last(p):
    use(p)  # ordinary


def other():
    c = ident('clean')
    use(c)
