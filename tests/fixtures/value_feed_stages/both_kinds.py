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
    cmd = request.GET.get("cmd")  # seed
    tmp = "ls {}".format(
        cmd,
    )
    cmd = tmp
    os.system(cmd + other)  # sink


def django_one(request):
    cmd = request.GET.get("cmd")  # seed
    tmp = "ls {}".format(
        cmd,
    )
    cmd = tmp
    os.system(cmd)  # sink


@app.route("/run")
def flask():
    other = request.args.get("other")
    cmd = request.args.get("cmd")  # seed
    tmp = "ls {}".format(
        cmd,
    )
    cmd = tmp
    os.system(cmd + other)  # sink


@app.route("/one")
def flask_one():
    cmd = request.args.get("cmd")  # seed
    cmd = "ls {}".format(
        cmd,
    )
    os.system(cmd)  # sink


@api.post("/run")
def fastapi(cmd: Item):  # seed
    other = os.getcwd()
    tmp = "ls {}".format(
        cmd,
    )
    cmd = tmp
    os.system(cmd + other)  # sink


def plain(cmd: Item):  # seed
    cmd = "ls {}".format(
        cmd,
    )
    os.system(cmd)  # sink
