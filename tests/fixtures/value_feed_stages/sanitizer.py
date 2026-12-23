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


def comment_first(src):  # seed
    safe = html.escape(
        # the text of the page
        src,
    )
    observe(safe)  # sink


def no_comment(src):  # seed
    safe = html.escape(
        src,
    )
    observe(safe)  # sink
