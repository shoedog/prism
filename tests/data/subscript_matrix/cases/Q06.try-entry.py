def case():
    t = src()
    d = {}
    k = "a"
    d[k] = t
    try:
        sink(d)
    finally:
        pass
