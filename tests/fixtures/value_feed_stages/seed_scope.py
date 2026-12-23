def wrapped_earlier(obj, src):
    observe(obj.value)  # sink
    obj.value = (
        src  # seed
    )
    return obj.value  # later


def one_line_earlier(obj, src):
    observe(obj.value)  # sink
    obj.value = src  # seed
    return obj.value  # later


def wrapped_read_after(obj, src, flag):
    if flag:
        obj.value = (
            src  # seed
        )
        observe(obj.value)  # later
    else:
        observe(obj.value)  # sink


def one_line_read_after(obj, src, flag):
    if flag:
        obj.value = src  # seed
        observe(obj.value)  # later
    else:
        observe(obj.value)  # sink


def wrapped_loop(obj, src, items):
    for item in items:
        observe(obj.value)  # sink
        obj.value = (
            src  # seed
        )
    return obj.value  # later


def one_line_loop(obj, src, items):
    for item in items:
        observe(obj.value)  # sink
        obj.value = src  # seed
    return obj.value  # later


def wrapped_read_before(obj, src, flag):
    if flag:
        observe(obj.value)  # sink
    else:
        obj.value = (
            src  # seed
        )
        observe(obj.value)  # later


def one_line_read_before(obj, src, flag):
    if flag:
        observe(obj.value)  # sink
    else:
        obj.value = src  # seed
        observe(obj.value)  # later
