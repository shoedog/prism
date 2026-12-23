import os


def source():
    return input()


def sink(x):
    pass


def ident(z):
    q = z
    return q


def use_a(x):
    sink(x)  # ordinary
    os.system(x)


def root():
    s = source()  # seed
    p = ident(s)
    w = ('' +
         s)
    r = ident(w)
    sink(r)  # added
    return s


def mid():
    r = root()
    return r


def top():
    a0 = root()
    a1 = a0
    a2 = a1
    v1 = mid()
    k1 = v1 + a2
    use_a(k1)
