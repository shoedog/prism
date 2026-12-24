def boom(c):
    if c:
        raise ValueError("b")
    return 0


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


def tr01(c):
    x = 0
    try:
        x = 1
        boom(c)
        x = 2
    except ValueError:
        y = x
    return x


def tr02(c):
    x = 0
    try:
        boom(c)
    except ValueError:
        x = 1
    else:
        x = 2
    return x


def tr03(c):
    x = 0
    try:
        x = 1
        boom(c)
    finally:
        y = x
        x = 3
    return x


def tr04(c):
    x = 0
    try:
        boom(c)
        x = 1
    except ValueError:
        x = 2
    finally:
        y = x
    return x


def tr05(c):
    x = 0
    try:
        x = 1
        boom(c)
        return x
    except ValueError:
        x = 2
    return x


def tr06(c):
    e = 0
    try:
        boom(c)
    except ValueError as e:
        y = e
    return 1


def tr07(c):
    x = 0
    try:
        x = 1
        boom(c)
    except KeyError:
        x = 2
    except ValueError:
        y = x
        x = 3
    return x


def tr08(c):
    x = 0
    try:
        try:
            x = 1
            boom(c)
            x = 2
        finally:
            y = x
    except ValueError:
        z = x
    return x


def tr09(c):
    x = 0
    try:
        x = 1
        boom(c)
        x = 2
    except ValueError:
        pass
    return x


def tr10(c):
    x = 0
    try:
        x = boom(c)
    except ValueError:
        return x
    return x


def tr11(c):
    x = 0
    for i in range(2):
        try:
            x = 1
            boom(c)
            x = 2
        except ValueError:
            continue
        x = 3
    return x


def tr12(c):
    x = 0
    try:
        boom(c)
        x = 1
    except ValueError:
        x = 2
        raise
    finally:
        y = x
    return x


def wi01(c):
    x = 0
    with Loud():
        x = 1
        boom(c)
        x = 2
    return x


def wi02(c):
    x = 0
    with Quiet():
        x = 1
        boom(c)
        x = 2
    return x


def wi03(c):
    x = 0
    with Quiet() as q:
        y = q
        x = 1
    return x


def wi04(c):
    x = 0
    with Quiet() as a, Loud() as b:
        x = a
        y = b
    return x


def wi05(c):
    x = 0
    with Quiet():
        with Loud():
            x = 1
            boom(c)
            x = 2
        x = 3
    return x


def wi06(c):
    x = 0
    with Quiet():
        x = 1
        if c:
            return x
        x = 2
    return x
