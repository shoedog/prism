def outer():
    def g():
        flt = request.args
        return flt

    def h():
        print(flt)

    return g, h
