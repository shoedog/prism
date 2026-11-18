"""Top-level JSON object events, decoding at most one array element at a time."""
import json
from compare_layers import require


def events(path):
    with path.open() as source:
        buf='';pos=0;eof=False
        def fill():
            nonlocal buf,pos,eof
            chunk=source.read(65536);eof=not chunk;buf=buf[pos:]+chunk;pos=0
        def peek():
            nonlocal pos
            while True:
                while pos<len(buf) and buf[pos].isspace():pos+=1
                if pos<len(buf):return buf[pos]
                if eof:return ''
                fill()
        def take(want):
            nonlocal pos
            require(peek()==want,'malformed JSON delimiter');pos+=1
        def value():
            nonlocal pos
            peek()
            while True:
                try:
                    obj,end=json.JSONDecoder().raw_decode(buf,pos)
                    # A scalar number can end exactly at a chunk boundary.
                    if end==len(buf) and not eof:fill();continue
                    pos=end;return obj
                except json.JSONDecodeError:
                    if eof:raise ValueError('truncated/malformed JSON')
                    fill()
        take('{');seen=set()
        if peek()!='}':
            while True:
                key=value();require(isinstance(key,str) and key not in seen,'duplicate/invalid JSON field');seen.add(key);take(':')
                if peek()=='[':
                    take('[');yield key,'array',None
                    if peek()!=']':
                        while True:
                            yield key,'item',value()
                            if peek()!=',':break
                            take(',')
                    take(']')
                else:yield key,'value',value()
                if peek()!=',':break
                take(',')
        take('}');require(peek()=='','trailing JSON')
