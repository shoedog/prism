import os
from flask import Flask, request
app = Flask(__name__)
class C:
    def __init__(self, p):
        consume(p)
@app.get('/')
def run():
    u = request.args.get('old')
    t = request.args.get('new')
    C(t)
    old = (
        u + u
    )
    consume(old)
def consume(value):
    os.system(value)
