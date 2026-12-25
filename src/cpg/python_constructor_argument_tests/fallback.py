import os
def g(w):
    os.system(w)
def h(v):
    g(v)
def ident(x):
    return x
class C:
    def __init__(self, p):
        h(p)
def run():
    t = input()
    first = ident(t)
    second = ident(t)
    print(first, second)
    C(t)
    a = t
    h(a)
