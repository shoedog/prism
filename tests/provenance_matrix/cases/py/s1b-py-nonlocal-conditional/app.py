def outer(flag):
    value = input()

    def inner():
        nonlocal value
        if flag:
            value = "fixed"
        return value

    return inner
