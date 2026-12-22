def a():
    value = input()
    return (lambda value: value)(0), value
