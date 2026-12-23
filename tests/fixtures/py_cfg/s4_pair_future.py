"""S4 rows of the pair certificate under postponed annotations."""
from __future__ import annotations


def ph01(x):
    def inner(y: x):
        return y
    return inner(1)


def ph02(x, c):
    if c:
        x = 1

    def inner(y=x) -> x:
        return y
    x = 2
    return inner()
