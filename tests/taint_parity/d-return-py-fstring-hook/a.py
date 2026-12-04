class Fixed:
    def __format__(self, spec):
        return "fixed"

def f(v: Fixed):
    return f"{v}"

def entry():
    y = Fixed()  # @SRC
    out = f(y)
    observe(out)  # @SINK
