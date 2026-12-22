def outer(arg):
    keep = arg

    def inner():
        return arg

    return inner, keep
