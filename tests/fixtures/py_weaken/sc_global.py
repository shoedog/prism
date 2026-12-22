G = 1
H = 2


def gl01():
    return G


def gl02(a):
    global G
    G = a
    return G


def gl03(a):
    G = a
    return G


def gl04(a):
    x = a

    def inner():
        return x

    x = 2
    return inner()


def gl05(a):
    x = a

    def inner():
        nonlocal x
        x = 3

    inner()
    return x


def gl06(a):
    x = a

    def inner():
        x = 4
        return x

    y = inner()
    return x


def gl07(a):
    x = a

    def inner(x):
        return x

    return inner(5)


def gl08(a):
    x = a

    def inner(y=x):
        return y

    x = 6
    return inner()


def gl09(a):
    x = a

    def inner():
        return x

    return inner


def gl10(a):
    x = a

    def mid():
        def leaf():
            return x
        return leaf()

    return mid()


def gl11(a):
    def inner():
        return late

    late = a
    return inner()


def gl12(a):
    x = a

    class K:
        y = x
        w = 7
        z = w

    return x, K.z


def gl15(a):
    x = a

    class K:
        x = 7
        z = x

    return x, K.z


def gl13(a):
    global H
    y = H
    H = a
    return y


def gl14(a):
    x = a

    def inner():
        nonlocal x
        y = x
        x = y + 1
        return x

    inner()
    return x
