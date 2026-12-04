def f(v: str):
    return True and v

def entry():
    y = input()  # @SRC
    out = f(y)
    observe(out)  # @SINK
