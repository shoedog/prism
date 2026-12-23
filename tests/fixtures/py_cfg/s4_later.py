"""S4 rows of the later slices: `with`, `try` without `finally`, and the `killed` rule of refused owners."""


def boom(c):
    if c:
        raise KeyError("b")
    return c


class Quiet:
    def __enter__(self):
        return self

    def __exit__(self, *a):
        return True


class Loud:
    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False


def wa01(a, c, d):
    x = a
    with Loud():
        if c:
            x = 1
        elif d:
            x = 2
    return x


def wa02(c):
    x = 0
    with Quiet():
        x = boom(c)
    return x


def wa03(a):
    q = a
    with Loud() as q, wrap(q) as r:
        y = r
    return y


def wrap(v):
    return Loud()


def wa04(xs):
    x = 0
    for v in xs:
        with Loud():
            if v:
                break
            x = v
    return x


def wa05(c):
    x = 0
    with Quiet():
        x = 1
        boom(c)
        return x
    return x


def ta01(c):
    x = 0
    try:
        x = boom(c)
    except ValueError:
        x = 1
    except KeyError:
        pass
    return x


def ta02(c, d):
    x = 0
    try:
        if d:
            x = 1
        elif c:
            boom(c)
    except KeyError as e:
        y = e
        return x
    else:
        x = x + 2
    return x


def ta03(xs):
    r = 0
    for v in xs:
        try:
            r = boom(v)
        except KeyError:
            continue
        r = 5
    return r


def ta04(c):
    try:
        x = 1
        y = boom(c)
    except KeyError:
        return x
    return y


def ta05(c):
    x = 0
    try:
        try:
            x = boom(c)
        except ValueError:
            x = 2
        x = 3
    except KeyError:
        y = x
    return x


def ta06(c):
    e = 0
    try:
        boom(c)
    except KeyError as e:
        y = 1
    return c


def tf01(c):
    x = 0
    try:
        x = boom(c)
    except KeyError:
        pass
    finally:
        y = x
    return x
