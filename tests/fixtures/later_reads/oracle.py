"""Run with python3.13 -B oracle.py SCRATCH to generate and execute the native fixtures."""

from pathlib import Path
import json
import os
import re
import subprocess
import sys

root = Path(sys.argv[1]).resolve()
prepare_only = "--prepare" in sys.argv[2:]
python = sys.executable

py_prelude = """def h(a):
    _ = a
    return 0

def g(q, p):
    print(p)

def g3(a, b, c):
    print(a, b, c)

def seen(p):
    print(p)

def first(p, q):
    print(p)

def value(q, p):
    return p

def ident(p):
    return p

def right(p):
    return p

class Box:
    id = 7

    def __init__(self, q=0, p=0):
        self.p = p

    def __str__(self):
        return str(self.id)

    def show(self):
        print(self.id)

"""
go_prelude = """package main

func h(a int) int {
    _ = a
    return 0
}

func g(q int, p int) {
    println(p)
}

func seen(p int) {
    println(p)
}

func first(p, q int) { println(p) }
func value(q, p int) int { return p }
func ident(p int) int { return p }
func right(p int) int { return p }
func three(a, b, c int) { println(a, b, c) }
func invoke(f func()) { f() }

type Box struct { id int; p int }
func ignoreBox(p Box) { _ = p.id }
func showBox(p Box) { q := p; println(q.id) }
func ignoreSlice(p []int) { _ = p[0] }
func showSlice(p []int) { q := p; println(q[0]) }
func ignorePointer(p *Box) { _ = p.id }
func showPointer(p *Box) { q := p; println(q.id) }

type Number int
func (n Number) show() {
    println(n)
}
func (n *Number) change() int {
    *n = 2
    return 0
}
func number(q int, p Number) { println(p) }

"""
rows = [
    ("py", "single", "g(0, @read@x)", "g(0,\n    @read@x)", "7"),
    ("go", "single", "g(0, @read@x)", "g(0,\n    @read@x)", "7"),
    ("py", "false_wrapped", "@lhs@y = h(\n    @first@x); seen(@read@x)\nprint(@sink@y)", "@lhs@y = h(\n    @first@x)\nseen(@read@x)\nprint(@sink@y)", "7\n0"),
    ("go", "false_wrapped", "@lhs@y := h(\n    @first@x); seen(@read@x)\nprintln(@sink@y)", "@lhs@y := h(\n    @first@x)\nseen(@read@x)\nprintln(@sink@y)", "7\n0"),
    ("py", "positional", "g(x, @read@x)", "g(x,\n    @read@x)", "7"),
    ("go", "positional", "g(x, @read@x)", "g(x,\n    @read@x)", "7"),
    ("py", "nested_argument", "g(h(x), @read@x)", "g(h(x),\n    @read@x)", "7"),
    ("go", "nested_argument", "g(h(x), @read@x)", "g(h(x),\n    @read@x)", "7"),
    ("py", "keyword", "g(x, p=@read@x)", "g(x,\n    p=@read@x)", "7"),
    ("py", "attribute_keyword", "@source@x = Box()\ng(x.id, p=@read@x.id)", "@source@x = Box()\ng(x.id,\n    p=@read@x.id)", "7"),
    ("py", "bare_after_attribute", "@source@x = Box()\ng(x.id, p=@read@x)", "@source@x = Box()\ng(x.id,\n    p=@read@x)", "7"),
    ("py", "constructor_positional", "c = Box(x, @read@x)\nprint(c.p)", "c = Box(x,\n    @read@x)\nprint(c.p)", "7"),
    ("py", "constructor_keyword", "c = Box(x, p=@read@x)\nprint(c.p)", "c = Box(x,\n    p=@read@x)\nprint(c.p)", "7"),
    ("go", "composite_literal", "b := Box{x, @read@x}\nprintln(b.p)", "b := Box{x,\n    @read@x}\nprintln(b.p)", "7"),
    ("py", "receiver", "@source@x = Box()\nk(x); @read@x.show()", "@source@x = Box()\nk(x)\n@read@x.show()", "7"),
    ("go", "receiver", "@source@x := Number(7)\nignore(x); @read@x.show()", "@source@x := Number(7)\nignore(x)\n@read@x.show()", "7"),
    ("py", "return_operand", "return h(x), @read@x", "return (h(x),\n    @read@x)", "7"),
    ("go", "return_operand", "return h(x), @read@x", "return h(x),\n    @read@x", "7"),
    ("py", "assignment", "h(x); @lhs@y = @read@x\nprint(@sink@y)", "h(x)\n@lhs@y = @read@x\nprint(@sink@y)", "7"),
    ("go", "assignment", "h(x); @lhs@y := @read@x\nprintln(@sink@y)", "h(x)\n@lhs@y := @read@x\nprintln(@sink@y)", "7"),
    ("py", "sink_operands", "print(h(x), @read@x)", "print(h(x),\n    @read@x)", "0 7"),
    ("go", "sink_operands", "println(h(x), @read@x)", "println(h(x),\n    @read@x)", "0 7"),
    ("py", "statements", "h(x); g(0, @read@x)", "h(x)\ng(0, @read@x)", "7"),
    ("go", "statements", "h(x); g(0, @read@x)", "h(x)\ng(0, @read@x)", "7"),
    ("py", "comprehension", "print([h(x) + @read@x for _ in (0,)])", "print([h(x) +\n    @read@x for _ in (0,)])", "[7]"),
    ("go", "loop_analogue", "total := 0\nfor i := 0; i < 1; i++ { h(x); total += @read@x }\nprintln(total)", "total := 0\nfor i := 0; i < 1; i++ {\n    h(x)\n    total += @read@x\n}\nprintln(total)", "7"),
    ("py", "condition", "if (h(x) == 0 and @read@x == 7):\n    print(7)", "if (h(x) == 0 and\n    @read@x == 7):\n    print(7)", "7"),
    ("go", "condition", "if h(x) == 0 && @read@x == 7 {\n    println(7)\n}", "if h(x) == 0 &&\n    @read@x == 7 {\n    println(7)\n}", "7"),
    ("py", "walrus", "g3(@first@x, (@write@x := 1), @read@x)", "g3(@first@x, (@write@x := 1),\n    @read@x)", "7 1 1"),
    ("py", "write_between", "seen(@first@x); @write@x = 2; g(0, @read@x)", "seen(@first@x)\n@write@x = 2\ng(0, @read@x)", "7\n2"),
    ("go", "write_between", "seen(@first@x); @write@x = 2; g(0, @read@x)", "seen(@first@x)\n@write@x = 2\ng(0, @read@x)", "7\n2"),
    ("py", "shadow", "h(x); [g(0, @read@x) for x in (0,)]", "h(x)\n[g(0, @read@x) for x in (0,)]", "0"),
    ("go", "shadow", "h(x); { x := 0; g(0, @read@x) }", "h(x)\n{\n    x := 0\n    g(0, @read@x)\n}", "0"),
    ("py", "false_feed", "@lhs@y = h(@first@x); seen(@read@x)\nprint(@sink@y)", "@lhs@y = h(@first@x)\nseen(@read@x)\nprint(@sink@y)", "7\n0"),
    ("go", "false_feed", "@lhs@y := h(@first@x); seen(@read@x)\nprintln(@sink@y)", "@lhs@y := h(@first@x)\nseen(@read@x)\nprintln(@sink@y)", "7\n0"),
    ("py", "first_formal", "first(x, @read@x)", "first(x,\n    @read@x)", "7"),
    ("go", "first_formal", "first(x, @read@x)", "first(x,\n    @read@x)", "7"),
    ("py", "assigned_call", "@lhs@y = value(h(x), @read@x)\nprint(@sink@y)", "@lhs@y = value(h(x),\n    @read@x)\nprint(@sink@y)", "7"),
    ("go", "assigned_call", "@lhs@y := value(h(x), @read@x)\nprintln(@sink@y)", "@lhs@y := value(h(x),\n    @read@x)\nprintln(@sink@y)", "7"),
    ("py", "sum_identity", "@lhs@y = ident(x) + right(@read@x)\nprint(@sink@y)", "@lhs@y = (ident(x) +\n    right(@read@x))\nprint(@sink@y)", "14"),
    ("go", "sum_identity", "@lhs@y := ident(x) + right(@read@x)\nprintln(@sink@y)", "@lhs@y := ident(x) +\n    right(@read@x)\nprintln(@sink@y)", "14"),
    ("py", "sum_constant", "@lhs@y = h(x) + right(@read@x)\nprint(@sink@y)", "@lhs@y = (h(x) +\n    right(@read@x))\nprint(@sink@y)", "7"),
    ("go", "sum_constant", "@lhs@y := h(x) + right(@read@x)\nprintln(@sink@y)", "@lhs@y := h(x) +\n    right(@read@x)\nprintln(@sink@y)", "7"),
    ("py", "returned_call", "return value(h(x), @read@x)", "return value(h(x),\n    @read@x)", "7"),
    ("go", "returned_call", "return value(h(x), @read@x)", "return value(h(x),\n    @read@x)", "7"),
    ("py", "same_callee", "g(@first@x, 0); g(0, @read@x)", "g(@first@x, 0)\ng(0, @read@x)", "0\n7"),
    ("go", "same_callee", "g(@first@x, 0); g(0, @read@x)", "g(@first@x, 0)\ng(0, @read@x)", "0\n7"),
    ("py", "conditional_order", "@lhs@y = value(0, @first@x) if x else @read@x\nprint(@sink@y)", "@lhs@y = (value(0, @first@x)\n    if x else @read@x)\nprint(@sink@y)", "7"),
    ("go", "conditional_order", "if x != 0 { g(0, @read@x) } else { seen(x) }", "if x != 0 {\n    g(0, @read@x)\n} else {\n    seen(x)\n}", "7"),
    ("py", "three_reads", "g3(x, @middle@x, @read@x)", "g3(x,\n    @middle@x,\n    @read@x)", "7 7 7"),
    ("go", "three_reads", "three(x, @middle@x, @read@x)", "three(x,\n    @middle@x,\n    @read@x)", "7 7 7"),
    ("py", "write_before", "seen(x)\nx = 2; g(x, @read@x)", "seen(x)\nx = 2\ng(x,\n    @read@x)", "7\n2"),
    ("go", "write_before", "seen(x)\nx = 2; g(x, @read@x)", "seen(x)\nx = 2\ng(x,\n    @read@x)", "7\n2"),
    ("py", "write_after", "g(x, @read@x); x = 2\nseen(x)", "g(x,\n    @read@x)\nx = 2\nseen(x)", "7\n2"),
    ("go", "write_after", "g(x, @read@x); x++\nseen(x)", "g(x,\n    @read@x)\nx++\nseen(x)", "7\n8"),
    ("py", "wrapped_call", "g(\n    x, @read@x,\n)", "g(\n    x,\n    @read@x,\n)", "7"),
    ("go", "wrapped_call", "g(\n    x, @read@x,\n)", "g(\n    x,\n    @read@x,\n)", "7"),
    ("py", "comprehension_call", "[g(x, @read@x) for _ in (0,)]", "[g(x,\n    @read@x) for _ in (0,)]", "7"),
    ("py", "default", "def inner(p=value(x, @read@x)):\n    print(p)\ninner()", "def inner(p=value(x,\n    @read@x)):\n    print(p)\ninner()", "7"),
    ("py", "field", "@source@x = Box()\ng(x.id, @read@x.id)", "@source@x = Box()\ng(x.id,\n    @read@x.id)", "7"),
    ("go", "field", "@source@x := Box{id: 7}\ng(x.id, @read@x.id)", "@source@x := Box{id: 7}\ng(x.id,\n    @read@x.id)", "7"),
    ("go", "field_write", "@source@x := Box{}\nx.id = 1\nignoreBox(x); x.id = 2; showBox(@read@x)", "@source@x := Box{}\nx.id = 1\nignoreBox(x)\nx.id = 2\nshowBox(@read@x)", "2"),
    ("py", "field_write", "@source@x = Box()\nh(x.id); x.id = 2; g(0, @read@x)", "@source@x = Box()\nh(x.id)\nx.id = 2\ng(0, @read@x)", "2"),
    ("go", "index_write", "@source@x := []int{1}\nignoreSlice(x); x[0] = 2; showSlice(@read@x)", "@source@x := []int{1}\nignoreSlice(x)\nx[0] = 2\nshowSlice(@read@x)", "2"),
    ("py", "index_write", "@source@x = [1]\nh(x[0]); x[0] = 2; g(0, @read@x)", "@source@x = [1]\nh(x[0])\nx[0] = 2\ng(0, @read@x)", "[2]"),
    ("go", "pointer_write", "@source@x := new(Box)\nx.id = 1\nignorePointer(x); *x = Box{id: 2}; showPointer(@read@x)", "@source@x := new(Box)\nx.id = 1\nignorePointer(x)\n*x = Box{id: 2}\nshowPointer(@read@x)", "2"),
    ("go", "aliased_field_write", "@source@x := Box{}\nx.id = 1\np := &x\nignoreBox(x); p.id = 2; showBox(@read@x)", "@source@x := Box{}\nx.id = 1\np := &x\nignoreBox(x)\np.id = 2\nshowBox(@read@x)", "2"),
    ("go", "address_taken", "g(x, @read@x); _ = &x", "g(x,\n    @read@x)\n_ = &x", "7"),
    ("py", "escaped_store", "def change():\n    nonlocal x\n    x = 2\n    return 0\ng(h(x) + change(), @read@x)", "def change():\n    nonlocal x\n    x = 2\n    return 0\ng(h(x) + change(),\n    @read@x)", "2"),
    ("go", "escaped_store", "ref := &x\nchange := func() int { *ref = 2; return 0 }\ng(h(x) + change(), @read@x)", "ref := &x\nchange := func() int { *ref = 2; return 0 }\ng(h(x) + change(),\n    @read@x)", "2"),
    ("go", "implicit_address", "@source@x := Number(7)\nnumber(x.change(), @read@x)", "@source@x := Number(7)\nnumber(x.change(),\n    @read@x)", "2"),
]

for form, before, after in [
    ("bound", "f := func() {", "}\nf()"),
    ("callback", "invoke(func() {", "})"),
    ("iife", "func() {", "}()"),
    ("goroutine", "done := make(chan struct{})\ngo func() {", "close(done)\n}()\n<-done"),
    ("defer", "defer func() {", "}()"),
]:
    rows.append(("go", "literal_" + form,
                 f"{before}\n    @source@x := 7\n    h(@first@x); g(0, @read@x)\n{after}",
                 f"{before}\n    @source@x := 7\n    h(@first@x)\n    g(0, @read@x)\n{after}", "7"))

rows += [
    ("go", "literal_capture", "func() { h(@first@x); g(0, @read@x) }()",
     "func() {\n    h(@first@x)\n    g(0, @read@x)\n}()", "7"),
    ("go", "literal_then_outside", "func() { h(@first@x); g(0, @read@x) }(); seen(@outside@x)",
     "func() {\n    h(@first@x)\n    g(0, @read@x)\n}()\nseen(@outside@x)", "7\n7"),
    ("go", "literal_outside_first", "h(@first@x); func() { g(0, @read@x) }()",
     "h(@first@x)\nfunc() {\n    g(0, @read@x)\n}()", "7"),
    ("go", "literal_inside_first", "func() { h(@first@x) }(); g(0, @read@x)",
     "func() {\n    h(@first@x)\n}()\ng(0, @read@x)", "7"),
    ("go", "sibling_literals", "func() { h(@first@x) }(); func() { g(0, @read@x) }()",
     "func() {\n    h(@first@x)\n}()\nfunc() {\n    g(0, @read@x)\n}()", "7"),
    ("go", "literal_capture_write", "func() { seen(@first@x); @write@x = 2; g(0, @read@x) }()",
     "func() {\n    seen(@first@x)\n    @write@x = 2\n    g(0, @read@x)\n}()", "7\n2"),
    ("go", "literal_outer_write", "@write@x = 2; func() { h(@first@x); g(0, @read@x) }()",
     "@write@x = 2\nfunc() {\n    h(@first@x)\n    g(0, @read@x)\n}()", "2"),
    ("py", "nested_own", "def inner():\n    @source@x = 7\n    h(@first@x); g(0, @read@x)\ninner()",
     "def inner():\n    @source@x = 7\n    h(@first@x)\n    g(0, @read@x)\ninner()", "7"),
    ("py", "nested_capture", "def inner(): h(@first@x); g(0, p=@read@x)\ninner()",
     "def inner():\n    h(@first@x)\n    g(0, p=@read@x)\ninner()", "7"),
    ("py", "nested_method", "class Outer:\n    class Inner:\n        def run(self): h(@first@x); g(0, @read@x)\nOuter.Inner().run()",
     "class Outer:\n    class Inner:\n        def run(self):\n            h(@first@x)\n            g(0, @read@x)\nOuter.Inner().run()", "7"),
    ("py", "nested_capture_write",
     "def inner():\n    nonlocal x\n    seen(@first@x); @write@x = 2; g(0, @read@x)\ninner()",
     "def inner():\n    nonlocal x\n    seen(@first@x)\n    @write@x = 2\n    g(0, @read@x)\ninner()", "7\n2"),
]

def program(lang, name, body):
    initial = {"py": "@source@x = 7", "go": "@source@x := 7"}[lang]
    if "@source@" not in body:
        body = initial + "\n" + body
    content = "\n".join("    " + l for l in body.splitlines())
    if lang == "py":
        pre = py_prelude + "def k(a):\n    _ = a\n\n"
        if name == "return_operand":
            return pre + f"def values():\n{content}\n\ndef run():\n    a, b = values()\n    print(b)\n\nrun()\n"
        if name == "returned_call":
            return pre + f"def values():\n{content}\n\nprint(values())\n"
        return pre + f"def run():\n{content}\n\nrun()\n"
    pre = go_prelude + "func ignore(n Number) { _ = n }\n\n"
    if name == "return_operand":
        return pre + f"func values() (int, int) {{\n{content}\n}}\nfunc realMain() {{\n    _, b := values()\n    println(b)\n}}\nfunc main() {{ realMain() }}\n"
    if name == "returned_call":
        return pre + f"func values() int {{\n{content}\n}}\nfunc main() {{ println(values()) }}\n"
    return pre + f"func realMain() {{\n{content}\n}}\nfunc main() {{ realMain() }}\n"

def fixtures():
    cases = []
    for lang, name, one, split, expected in rows:
        for arm, body in (("one", one), ("split", split)):
            folder = root / "cases" / lang / name / arm
            folder.mkdir(parents=True, exist_ok=True)
            path = folder / ("app.py" if lang == "py" else "main.go")
            tagged = program(lang, name, body)
            marks = {}
            count = 0
            for match in re.finditer(r"@(\w+)@", tagged):
                marks[match[1]] = match.start() - count
                count += len(match[0])
            clean = re.sub(r"@(\w+)@", "", tagged)
            path.write_text(clean)
            if lang == "go":
                (folder / "go.mod").write_text("module issue1232\n\ngo 1.22\n")
            cases.append(dict(lang=lang, name=name, arm=arm, path=str(path), marks=marks, expected=expected))
    (root / "cases.json").write_text(json.dumps(cases, indent=2))
    return cases

if __name__ == "__main__":
    cases = fixtures()
    if prepare_only:
        print(f"{len(cases)} fixtures")
        sys.exit()
    env = dict(os.environ, GOPROXY="off", GOSUMDB="off", GOTOOLCHAIN="local",
               GOENV="off", GOWORK="off", GOCACHE=str(root / "go-cache"),
               GOMODCACHE=str(root / "go-mod-cache"), GOMAXPROCS="3")
    for case in cases:
        path = Path(case["path"])
        command = [str(python), str(path)] if case["lang"] == "py" else ["go", "run", "-p=3", "."]
        run = subprocess.run(command, cwd=path.parent, env=env, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, check=True)
        answer = run.stdout.strip()
        assert answer == case["expected"], (case["name"], case["arm"], answer, case["expected"])
        print(case["lang"], case["name"], case["arm"], repr(answer), flush=True)
