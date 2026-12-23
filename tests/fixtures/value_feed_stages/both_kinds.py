import os

from django.http import HttpResponse
from fastapi import FastAPI
from flask import Flask, request
from pydantic import BaseModel

app = Flask(__name__)
api = FastAPI()


class Item(BaseModel):
    name: str


def django(request):
    other = request.GET.get("other")
    cmd = request.GET.get("cmd")  # read
    tmp = "ls {}".format(
        cmd,
    )
    cmd = tmp
    os.system(cmd + other)  # sink


def django_one(request):
    cmd = request.GET.get("cmd")  # read
    tmp = "ls {}".format(
        cmd,
    )
    cmd = tmp
    os.system(cmd)  # sink


def same(value):
    return value


def django_parameter(request):  # read
    text = str(
        request,
    )
    if os.getcwd():
        cmd = same(same(same(request)))
    else:
        cmd = text
    os.system(cmd)  # sink


@app.route("/run")
def flask():
    other = request.args.get("other")
    cmd = request.args.get("cmd")  # read
    tmp = "ls {}".format(
        cmd,
    )
    cmd = tmp
    os.system(cmd + other)  # sink


@app.route("/one")
def flask_one():
    cmd = request.args.get("cmd")  # read
    cmd = "ls {}".format(
        cmd,
    )
    os.system(cmd)  # sink


@api.post("/run")
def fastapi(cmd: Item):  # read
    other = os.getcwd()
    tmp = "ls {}".format(
        cmd,
    )
    cmd = tmp
    os.system(cmd + other)  # sink


def plain(cmd: Item):  # read
    cmd = "ls {}".format(
        cmd,
    )
    os.system(cmd)  # sink
