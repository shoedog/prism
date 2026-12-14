def f(v: str):
    return v[0]

def entry():
    y = input()  # @SRC
    out = f(y)
    observe(out)  # @SINK
