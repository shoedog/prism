import os


def source():
    return input()


def sink(x):
    pass


def use_a(x):
    sink(x)  # ordinary
    os.system(x)


def use_b(y):
    sink(y)  # added
    os.system(y)


def root():
    s = source()  # seed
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
    w0 = root()
    w = ('' +
         w0)
    v2 = mid()
    k2 = v2 + w
    use_b(k2)
