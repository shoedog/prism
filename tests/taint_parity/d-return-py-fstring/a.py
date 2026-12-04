def f(p):
    v = p
    return f"text:{v}"

def entry():
    y = input()  # @SRC
    out = f(y)
    observe(out)  # @SINK
