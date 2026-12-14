def f(p):
    v = p
    return (v, 'fixed')

def entry():
    y = input()  # @SRC
    out = f(y)
    observe(out)  # @SINK
