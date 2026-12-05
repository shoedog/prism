def case():
    t = src()
    d = {}
    k = "a"
    try:
        d[k] = t
    finally:
        pass
    sink(d)
