def outer(user_in):
    def inner():
        return user_in
    return inner
