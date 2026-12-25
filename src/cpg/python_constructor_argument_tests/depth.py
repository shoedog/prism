events = []
def terminal(value):
    events.append(value)
def relay(value):
    terminal(value)
class C:
    def __init__(self, p, level=0):
        if level:
            C(p, 0)
        relay(p)
def run(t):
    C(t, 1)
run("token")
assert events == ["token", "token"]
