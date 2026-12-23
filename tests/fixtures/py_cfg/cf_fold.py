def boom(c):
    if c:
        raise ValueError("b")
    return 0


class Quiet:
    def __enter__(self):
        return self

    def __exit__(self, *a):
        return True


class Failing:
    def __enter__(self):
        raise ValueError("enter")

    def __exit__(self, *a):
        return False


class Items:
    def __init__(self, vals):
        self.vals = list(vals)

    def __aiter__(self):
        return self

    async def __anext__(self):
        if not self.vals:
            raise StopAsyncIteration
        return self.vals.pop(0)


class ACm:
    async def __aenter__(self):
        return self

    async def __aexit__(self, *a):
        return False


def run(coro):
    try:
        while True:
            coro.send(None)
    except StopIteration as stop:
        return stop.value


def clauses(c, d, e):
    x = 0
    if c:
        "literal"
    elif (
        d
    ):
        ...
    elif e:
        pass
    else:
        x = 1
    return x


def loop_else():
    x = 0
    while (1):
        for _ in ():
            raise AssertionError
        else:
            x = 1; break
    return x


def pending_return():
    try:
        return 0
    finally:
        x = 1
    return x


def groups():
    try:
        raise ExceptionGroup("both", [ValueError(), TypeError()])
    except* ValueError:
        x = 1
    except* TypeError:
        y = x
    return y


async def async_cleanup(xs, cm):
    x = 0
    async for _ in xs:
        async with cm:
            try: continue
            finally: x = 1
    return x


def drive_async_cleanup(vals):
    return run(async_cleanup(Items(vals), ACm()))


def sl01(a, c):
    x = a
    if c: x = 1
    return x


def sl02(a, c):
    x = a
    if c: return x
    x = 2
    return x


def sl03(xs):
    x = 0
    for _ in xs:
        x = 1; break
    return x


def el01(a, c, d):
    x = a
    if c:
        y = 1
    elif (x := d):
        y = 2
    else:
        y = x
    return x


def fh01(x):
    for _ in (x,):
        x = 1
    return x


def fh02(xs):
    for _ in (x := xs):
        x = 1
    return x


def fh03(xs, ys):
    r = 0
    for xs in ys:
        for _ in xs:
            r = r + 1
        xs = ()
    return r


def lt01(a):
    x = a
    if False:
        x = 1
    return x


def lt02(a):
    x = a
    while 0:
        x = 1
    return x


def lt03(a):
    x = a
    for _ in ():
        x = 1
    return x


def lt04(a):
    x = a
    if 1:
        y = x
    else:
        x = 2
    return x


def fj01(xs):
    x = 0
    for _ in xs:
        try:
            break
        finally:
            x = 2
    return x


def fj02(xs):
    x = 0
    for i in xs:
        x = 1
        try:
            continue
        finally:
            x = 2
    return x


def fj03(xs, c):
    x = 0
    for _ in xs:
        try:
            if c:
                x = 1
                break
            x = 2
        finally:
            y = 0
        z = x
    return x


def fj04(xs, ys):
    x = 0
    for _ in xs:
        for _ in ys:
            x = 1
        else:
            x = 2
            break
        x = 3
    return x


def fj05(c):
    x = 0
    try:
        if c:
            return x
        x = 1
    finally:
        x = 2
    return x


def pr01(c):
    x = 0
    with Quiet():
        x = boom(c)
    return x


def pe01(c, d):
    x = 0
    try:
        boom(d)
    except ValueError:
        x = 9
    else:
        x = 1
        boom(c)
        x = 2
    finally:
        y = x
    return y


def pe02(c):
    x = 0
    try:
        try:
            x = 1
            boom(c)
        finally:
            x = 2
    except ValueError:
        y = x
    return x


def wm01():
    x = 0
    with Quiet(), Failing():
        x = 1
    return x


def al01(c):
    e = 0
    try:
        boom(c)
    except ValueError as e:
        y = e
    return e


def op01(c, d):
    x = 0
    if c:
        try:
            boom(d)
        except ValueError:
            pass
    else:
        x = 1
    return x


def nd03(c):
    x = 1
    if c:
        def g():
            x = 2
            return x
        y = x
    return x


def dd01(c):
    x = 1
    if c:
        x = 2
        def g(a=x):
            return a
    return x


def fj06():
    x = 0
    while True:
        try:
            break
        finally:
            x = 2
    return x


async def ac02(xs, cm):
    x = 0
    async for _ in xs:
        async with cm:
            try:
                continue
            finally:
                x = 1
    return x


def drive_ac02(vals):
    return run(ac02(Items(vals), ACm()))


async def ac03(xs):
    r = 0
    async for v in xs:
        if v:
            r = 1
            continue
        r = 2
    else:
        r = r + 10
    return r


def drive_ac03(vals):
    return run(ac03(Items(vals)))


def raiser(k):
    if k == 1:
        raise KeyError("k")
    if k == 2:
        raise ValueError("v")
    return 0


def hx01(k):
    x = 0
    try:
        x = 1
        raiser(k)
    except KeyError:
        x = 2
    except ValueError:
        y = x
        x = 3
    return x


def le02():
    x = 0
    while (1):
        for _ in ():
            raise AssertionError
        else:
            x = 1
            break
    return x
