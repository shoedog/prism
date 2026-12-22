def outer():
    value = input()

    def inner():
        nonlocal value
        return value

    return inner
