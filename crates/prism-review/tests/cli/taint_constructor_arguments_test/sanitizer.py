import html
events = []
def redirect(value):
    events.append(type(value).__name__)
class C:
    def __init__(self, p):
        redirect(p)
        clean = html.escape(p)
        redirect(clean)
def run():
    t = "<sample>"
    y = C(t)
    redirect(y)
run()
assert events == ["str", "str", "C"]
