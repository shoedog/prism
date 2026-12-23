import html


def once(p):
    return p


def outer(q):
    kept = once(q)
    return kept


def sanitized_wrapped(src):  # seed
    a = src
    b = a  # raw
    first = once(b)
    safe = html.escape(
        src,
    )
    second = once(safe)
    observe(second)  # sink


def sanitized_one_line(src):  # seed
    a = src
    b = a  # raw
    first = once(b)
    safe = html.escape(src)
    second = once(safe)
    observe(second)  # sink


def plain_wrapped(src):  # seed
    a = src
    b = a  # raw
    first = once(b)
    value = convert(  # value
        src,
    )
    second = once(value)
    observe(second)  # sink


def plain_one_line(src):  # seed
    a = src
    b = a  # raw
    first = once(b)
    value = convert(src)  # value
    second = once(value)
    observe(second)  # sink


def deeper_wrapped(src):  # seed
    first = outer(src)  # raw
    value = convert(  # value
        src,
    )
    second = once(value)
    observe(second)  # sink


def deeper_one_line(src):  # seed
    first = outer(src)  # raw
    value = convert(src)  # value
    second = once(value)
    observe(second)  # sink
