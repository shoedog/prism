def f(v: str):
    return "fixed".format(v)

def entry():
    y = input()  # @SRC
    out = f(y)
    observe(out)  # @SINK
