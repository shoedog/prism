def f(v: str):
    return "ls %s" % v

def entry():
    y = input()  # @SRC
    out = f(y)
    observe(out)  # @SINK
