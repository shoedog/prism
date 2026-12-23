import os
from flask import Flask, request

app = Flask(__name__)
VERSION = "1.0.1"  # elsewhere


@app.route("/added")
def added():
    name = request.args.get("name")  # seed
    command = "ls {}".format(
        name,  # argument
    )
    os.system(command)  # sink


@app.route("/both")
def both():
    flags = request.args.get("flags")  # seed
    command = flags
    name = request.args.get("name")  # second
    command = (command +
               name)
    os.system(command)  # sink


@app.route("/view")
def view():
    name = request.args.get("name")  # seed
    run(name)


def job(value):
    command = "ls {}".format(
        value,
    )
    run(command)


def load():
    text = read_text()  # changed
    job(text)


def run(command):
    os.system(command)  # sink
