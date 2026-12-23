"""S4 rows of design review round 2: effective transfer (P8), deletion, and the certified run's own checks.
et01 and et02 are the review's transfer witnesses, dl01 and dl05 its deletion witnesses; the rest are controls and
further members of the enumeration."""

TABLE = {}


def table_of(*names):
    return TABLE


def emit(v):
    return v


class Quiet:
    def __enter__(self):
        return self

    def __exit__(self, *a):
        return True


class Obj:
    value = 0


OBJ = Obj()


def et01(key, factory):
    factory()[key] = 0
    return key


def et02(key, obj):
    [key, obj.value] = (1, 2)
    return key


def et03(key, table):
    table[key] = 0
    return key


def et04(key, obj):
    (key, obj.value) = (1, 2)
    return key


def et05(key, other):
    [key, other] = (1, 2)
    return key, other


def et06(key, name):
    table_of(name)[key] = 0
    return key, name


def et07(key, table):
    table.setdefault("a", {})[key] = 0
    return key


def et08(key, factory):
    factory()[key] = 1
    factory()[key] += 1
    return key


def et09(key, table, c):
    key = 3
    if c:
        (table or TABLE)[key] = 0
    return key


def et10(key, factory):
    with Quiet():
        pass
    factory()[key] = 0
    return key


def et11(key, factory, other):
    if other:
        other = 1
    factory()[key] = 0
    return other


def et12(o, c):
    u = o
    if c:
        u += 1
    o = 2
    return o, u


def dl01(o):
    o.value = 1
    del o.value
    return o.value


def dl02(o):
    o.value = 1
    return o.value


def dl03(o, p):
    o.value = 1
    o = p
    return o.value


def dl04(o, p):
    o.part = p
    o.part.value = 1
    o.part = Obj()
    return o.part.value


def dl05():
    x = 1
    values = (x for _ in (0,))
    del x
    try:
        return next(values)
    except NameError:
        return 0


def dl06():
    x = 1
    values = (x for _ in (0,))
    return next(values)


def dl07():
    x = (1, 2)
    values = (v for v in x)
    del x
    return next(values)


def dl08():
    try:
        table_of()["missing"]
    except KeyError as e:
        values = (e for _ in (0,))
    try:
        return next(values)
    except NameError:
        return 0


def dl09(o, p):
    u = o
    o.value = 1
    del u.value
    return o.value


def dl10(o, c):
    o.value = 1
    if c:
        o.value = 2
    return o.value


def dl11():
    o = Obj()
    o.value = 1
    return o.value


def cr01(items, x):
    with Quiet():
        pass
    for item in items:
        x = 10
        emit(x)
        x = item
    return 1


def cr02(items, x):
    with Quiet():
        pass
    x = 1
    while x < 3:
        x = items[x]
    return x


def cr03(items, x):
    for item in items:
        with Quiet():
            pass
        if item:
            x = 10
        else:
            x = 11
        emit(x)
        x = item
    return 1
