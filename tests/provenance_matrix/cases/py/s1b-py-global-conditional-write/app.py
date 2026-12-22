def load():
    global value
    value = input()


def read(flag):
    global value
    if flag:
        value = "fixed"
    return value
