def f(v: str):
    return v if True else 'fixed'

def entry():
    y = input()  # @SRC
    out = f(y)
    observe(out)  # @SINK
