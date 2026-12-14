#!/usr/bin/env python3
"""Tables of the JS stable-local census. usage: analyze.py OUTDIR ROWS.tsv..."""
import csv, sys, collections, os, random

out = sys.argv[1]
os.makedirs(out, exist_ok=True)
rows = []
for p in sys.argv[2:]:
    with open(p) as f:
        for row in csv.DictReader(f, delimiter="\t"):
            rows.append(row)

def trunc(chain, n):
    return "<".join(chain.split("<")[:n])

def table(name, counter, head):
    with open(os.path.join(out, name), "w") as f:
        f.write(head + "\tcount\n")
        for k, v in counter.most_common():
            f.write(f"{k}\t{v}\n")

acc = [r for r in rows if r["verdict"] == "ACCEPT"]
table("table1-verdicts.tsv", collections.Counter(r["verdict"] for r in rows), "verdict")
table("table1b-corpus.tsv", collections.Counter(
    (r["corpus"], "ACCEPT" if r["verdict"] == "ACCEPT" else "REFUSED") for r in rows), "corpus,verdict")

def akey(r):
    p = r["dest_chain"].split("<")
    return p[0] + " < " + (p[1].split(".")[0] if len(p) > 1 else "")
def dkey(r):
    p = r["def_chain"].split("<")
    return " < ".join([p[0]] + [x.split(".")[0] for x in p[1:4]])

table("table2-anchor-key.tsv", collections.Counter(akey(r) for r in acc), "anchor_key(destination field < parent kind)")
table("table2-anchor-dest3.tsv", collections.Counter(trunc(r["dest_chain"], 3) for r in acc), "dest_chain(3)")
table("table2-anchor-dest-full.tsv", collections.Counter(r["dest_chain"] for r in acc), "dest_chain")
table("table2-dest-is-read.tsv", collections.Counter(r["dest_is_read"] for r in acc), "dest_is_read")
table("table2-to-kind.tsv", collections.Counter(r["to_kind"] for r in acc), "to_kind")
table("table3-def-key.tsv", collections.Counter(dkey(r) for r in acc), "def_key")
table("table3-def-chain-full.tsv", collections.Counter(r["def_chain"] for r in acc), "def_chain")
table("table3-def-width-exacttoken.tsv", collections.Counter(
    (r["def_width"] == "0", r["def_exact_token"]) for r in acc), "def_zero_width,def_exact_token")
table("table3-to-zero-width.tsv", collections.Counter(r["to_width"] == "0" for r in acc), "to_zero_width")
table("table3-init-kind.tsv", collections.Counter((r["def_is_formal"], r["init_kind"]) for r in acc), "def_is_formal,init_kind")
table("table3-param-info.tsv", collections.Counter(r["param_info"] for r in acc if r["def_is_formal"] == "true"), "param_info")
table("table3-declkw-program.tsv", collections.Counter(
    (r["decl_kw"], r["at_program"]) for r in acc if r["def_is_formal"] != "true"), "decl_kw,def_at_program")

def cls(r):
    sib = int(r["sibling_defs"]); dec = int(r["declarators_on_def_line"])
    tags = []
    if dec > 1: tags.append("multi_declarator_line")
    if sib > 0: tags.append("other_def_on_line")
    return "+".join(tags) or "alone"
accnf = [r for r in acc if r["def_is_formal"] != "true"]
table("table4-def-line-companions-all.tsv", collections.Counter(cls(r) for r in acc), "def_line_class (all accepted)")
table("table4b-declarator-defs.tsv", collections.Counter(cls(r) for r in accnf), "def_line_class (accepted declarator defs)")
table("table4c-declarator-defs-by-companion-init.tsv", collections.Counter(
    (cls(r), r["init_kind"]) for r in accnf if cls(r) != "alone"), "class,init_kind")
table("table4d-formal-defs.tsv", collections.Counter(cls(r) for r in acc if r["def_is_formal"] == "true"), "def_line_class (accepted formal defs)")

comp = [r for r in accnf if cls(r) != "alone"]
with open(os.path.join(out, "summary.txt"), "w") as f:
    f.write(f"rows {len(rows)} accepted {len(acc)} ({100*len(acc)/max(1,len(rows)):.1f}%)\n")
    f.write(f"accepted declarator-def rows {len(accnf)}; with a companion def or declarator on the def line {len(comp)}\n")
    f.write(f"accepted formal-def rows {len(acc)-len(accnf)}\n")
    f.write(f"accepted dest!=read {sum(1 for r in acc if r['dest_is_read']!='true')}\n")
print(open(os.path.join(out, "summary.txt")).read())

random.seed(7)
_cache = {}
def src(file, line):
    try:
        if file not in _cache:
            _cache[file] = open(file, errors="replace").read().split("\n")
        return _cache[file][line - 1].strip()[:170]
    except Exception:
        return "?"
def samples(name, keyf):
    groups = collections.defaultdict(list)
    for r in acc:
        groups[keyf(r)].append(r)
    with open(os.path.join(out, name), "w") as f:
        for k, rs in sorted(groups.items(), key=lambda kv: -len(kv[1])):
            pick = rs if len(rs) <= 10 else random.sample(rs, 10)
            f.write(f"## {k}  (n={len(rs)})\n")
            for r in pick:
                f.write(f"- {r['file']}:{r['line']} name={r['name']} dest_is_read={r['dest_is_read']}\n"
                        f"    READ LINE: {src(r['file'], int(r['line']))}\n"
                        f"    DEF  LINE {r['def_line']}: {src(r['file'], int(r['def_line']))}\n"
                        f"    dest_chain={r['dest_chain']}  def_chain={r['def_chain']} param={r['param_info']}\n")
samples("samples-anchor.txt", akey)
samples("samples-def.txt", dkey)
# companion rows (table 4): up to 30 listed
with open(os.path.join(out, "samples-companion.txt"), "w") as f:
    for r in random.sample(comp, min(30, len(comp))):
        f.write(f"- {r['file']}:{r['line']} name={r['name']} cls={cls(r)} init={r['init_kind']}\n"
                f"    READ LINE: {src(r['file'], int(r['line']))}\n"
                f"    DEF  LINE {r['def_line']}: {src(r['file'], int(r['def_line']))}\n")
