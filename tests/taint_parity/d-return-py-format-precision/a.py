def f(v: str):
    return "{0:.{1}}".format(v, limit())

def entry():
    y = input()  # @SRC
    out = f(y)
    observe(out)  # @SINK
