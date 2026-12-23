from django.http import HttpResponse
import os


def same(p):
    return p


def view(request):
    y = request.GET.get("y")  # seed
    x = (  # seed
        request.GET.get("x") or request.POST.get("x")
    )
    t = same(
        x,
    )
    os.system(y + t)  # sink
