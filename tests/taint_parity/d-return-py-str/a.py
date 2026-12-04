def f(v: str):
    return str(v)

def entry():
    y = input()  # @SRC
    out = f(y)
    observe(out)  # @SINK
