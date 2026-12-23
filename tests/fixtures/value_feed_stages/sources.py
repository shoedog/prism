import os


def shorter_route():
    a = first()  # seed
    b = second()  # seed
    u = a
    v = u
    t = v + (
        b
    )
    observe(t)


def equal_route():
    b = second()  # seed
    a = first()  # seed
    t = (a +
         b)
    observe(t)


def nearest_source():
    a = first()  # seed
    x = a
    b = second()  # seed
    x = (x +
         b)
    os.system(x)  # sink


def two_sources_added():
    a = first()  # seed
    b = second()  # seed
    x = wrap(
        a,
        b,
    )
    os.system(x)  # sink


def origin_below(ready):
    text = "ls"
    while ready():
        os.system(text)  # above
        name = first()  # seed
        text = str(
            name,
        )
    label = name + "x"
    os.system(label)  # sink
