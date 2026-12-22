def kc1(position, s):
    node_id = s.pop()
    if s:
        t = 1
    elif position:
        t = 2
    tab_order = [
        node_id
        for node_id in position
    ]
    tabs = [
        node_id
        for node_id in tab_order
    ]
    return tabs, t


def kc2(s, n):
    fi = s.pop()
    if s:
        t = 1
    elif n:
        t = 2
    lst = [
        fi
        for fi in range(n)
        if (
            fi
            and fi != 1
        )
    ]
    return lst, t


def kc3(a, c, d, order):
    x = a
    if c:
        x = 1
    elif d:
        x = 2
    return [
        x + v
        for v in order
    ]


def kc4(a, c, d):
    x = a
    if c:
        x = 1
    elif d:
        x = 2
    return [
        v
        for v in x
    ]


def kc5(a, c, d, rows):
    x = a
    if c:
        x = 1
    elif d:
        x = 2
    return {
        k: [
            x
            for x in r
        ]
        for k, r in rows
    }
