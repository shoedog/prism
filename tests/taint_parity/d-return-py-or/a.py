def f(v: str):
    return v or ''

def entry():
    y = input()  # @SRC
    out = f(y)
    observe(out)  # @SINK
