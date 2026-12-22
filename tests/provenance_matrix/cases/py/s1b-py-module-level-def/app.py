import os

SECRET = os.environ["X"]


def use():
    return SECRET
