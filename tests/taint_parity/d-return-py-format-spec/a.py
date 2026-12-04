def f(v: str):
    return "{:.1}".format(v)

def entry():
    y = input()  # @SRC
    out = f(y)
    observe(out)  # @SINK
