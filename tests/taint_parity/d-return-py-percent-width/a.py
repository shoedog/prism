def f(v: str):
    return "ls%4s" % v

def entry():
    y = input()  # @SRC
    out = f(y)
    observe(out)  # @SINK
