class C:
    def __init__(self, p):
        print(p)
        return p

def first(t):
    C(t)

def explicit(obj: C, safe):
    y = obj.__init__(safe)
    print(y)

try:
    first("token")
except TypeError:
    pass
else:
    raise AssertionError("construction must reject the initializer's result")
obj = object.__new__(C)
assert obj.__init__("safe") == "safe"
