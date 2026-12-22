import os
from flask import request as req_obj

with open(os.environ["CFG"]) as handle:
    pass
for entry in os.environ["LIST"].split(","):
    pass
TOTAL = 0
TOTAL += int(os.environ["N"])


def use():
    return req_obj, handle, entry, TOTAL
