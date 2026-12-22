def b():
    value = input()
    def inner(value, other=value):
        return other
    return inner
