import html


def first_on_the_target_line(src):  # seed
    safe = html.escape(src +
                       src)
    observe(safe)  # sink


def both_wrapped(src):  # seed
    safe = html.escape(
        src +
        src
    )
    observe(safe)  # sink


def second_route(src):  # seed
    safe = html.escape(src +
                       src)
    safe += pad(
        src,
    )
    observe(safe)  # sink
