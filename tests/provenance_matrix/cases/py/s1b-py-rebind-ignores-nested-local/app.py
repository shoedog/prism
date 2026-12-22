def outer():
    val = input()

    def inner():
        val = 5
        return val

    inner()
    val = val.strip()
    return val
