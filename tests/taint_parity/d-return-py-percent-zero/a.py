def f(v: str):
    return "%.0s" % v

def entry():
    y = input()  # @SRC
    out = f(y)
    observe(out)  # @SINK
