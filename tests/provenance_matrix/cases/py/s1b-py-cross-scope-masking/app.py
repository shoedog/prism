def a():
    key = "lit"
    return key

def b(request):
    key = request.args["k"]
    return key
