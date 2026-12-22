def outer():
    value = input()

    def inner():
        nonlocal value
        value = "fixed"
        return value

    return inner
