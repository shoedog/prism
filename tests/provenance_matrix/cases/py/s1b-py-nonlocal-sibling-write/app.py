def outer():
    value = "fixed"

    def setter():
        nonlocal value
        value = input()

    def getter():
        return value

    return setter, getter
