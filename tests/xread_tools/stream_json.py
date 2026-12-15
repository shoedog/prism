"""Bounded JSON input for campaign arrays and top-level object fields."""
import json
import sys


class Reader:
    def __init__(self, source, *, share_keys=False):
        self.source = source
        self.buffer = ''
        self.pos = 0
        self.eof = False
        # raw_decode clears its field-name memo between rows. Share names just
        # as json.load does within a whole document, without retaining its text.
        hook = (lambda obj: {sys.intern(k): v for k, v in obj.items()}) if share_keys else None
        self.decoder = json.JSONDecoder(object_hook=hook)

    def fill(self):
        chunk = self.source.read(65536)
        self.eof = not chunk
        self.buffer = self.buffer[self.pos:] + chunk
        self.pos = 0

    def peek(self):
        while True:
            while self.pos < len(self.buffer) and self.buffer[self.pos] in ' \n\r\t':
                self.pos += 1
            if self.pos < len(self.buffer):
                return self.buffer[self.pos]
            if self.eof:
                return ''
            self.fill()

    def take(self, token):
        if self.peek() != token:
            raise ValueError('malformed JSON delimiter')
        self.pos += 1

    def value(self):
        self.peek()
        while True:
            try:
                obj, end = self.decoder.raw_decode(self.buffer, self.pos)
            except json.JSONDecodeError:
                if self.eof:
                    raise
            else:
                # A numeric prefix can look complete at the read boundary.
                if self.eof or (end < len(self.buffer) and self.buffer[end] in ',]}: \n\r\t'):
                    self.pos = end
                    return obj
            self.fill()

    def elements(self, opening, closing):
        self.take(opening)
        if self.peek() != closing:
            while True:
                yield
                if self.peek() != ',':
                    break
                self.take(',')
        self.take(closing)

    def items(self):
        for _ in self.elements('[', ']'):
            yield self.value()

    def keys(self):
        for _ in self.elements('{', '}'):
            key = self.value()
            if not isinstance(key, str):
                raise ValueError('invalid JSON field')
            self.take(':')
            yield key

    def finish(self):
        if self.peek():
            raise ValueError('trailing JSON')


def array_items(path):
    with path.open() as source:
        reader = Reader(source, share_keys=True)
        yield from reader.items()
        reader.finish()


def events(path):
    with path.open() as source:
        reader = Reader(source)
        seen = set()
        for key in reader.keys():
            if key in seen:
                raise ValueError('duplicate JSON field')
            seen.add(key)
            if reader.peek() == '[':
                yield key, 'array', None
                for item in reader.items():
                    yield key, 'item', item
            else:
                yield key, 'value', reader.value()
        reader.finish()
