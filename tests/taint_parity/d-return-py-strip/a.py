def f(v: str):
    return v.strip()

def entry():
    y = input()  # @SRC
    out = f(y)
    observe(out)  # @SINK
