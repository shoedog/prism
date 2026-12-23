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
