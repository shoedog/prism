def f(v: str):
    return "ls {x}".format(x=v)

def entry():
    y = input()  # @SRC
    out = f(y)
    observe(out)  # @SINK
