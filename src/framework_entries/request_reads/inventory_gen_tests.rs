//! Module-path resolution, generated cases (lane 6 port, S1a fold 4). Rows are written by the
//! resolution generator: small trees over a fixed alphabet answered by the frozen script copy's
//! resolver and by `Inventory::resolve`, one row per distinct outcome-shape class (312 rows).
//! Columns: files (`path` holds `x = 1`; `path=rej|big|latin|bin|unreadable|gitfile`; `path=dir` an
//! empty directory (a submodule not checked out); `path->target` a symlink;
//! `path=>target` a directory symlink to a sibling package), module, level, importing file, the
//! port's answer (`source:<path>`, `absent`, `namespace` or `withheld`), the script's answer.
//! Soundness property checked on every row: the port answers a source only where the script answers
//! the same source.
use super::inventory::{Inventory, ModuleLookup};
use std::fs;
use std::path::Path;

const ROWS: &str = "\
s0.py;z.py | s0 | 0 | z.py | source:s0.py | source:s0.py
s12/c.py;z.py |  | 1 | s12/c.py | namespace | absent
s12/c.py;z.py | c | 1 | s12/c.py | source:s12/c.py | source:s12/c.py
p/__init__.py;p/z.py | p | 0 | p/z.py | source:p/__init__.py | source:p/__init__.py
p/__init__.py;p/z.py |  | 1 | p/z.py | source:p/__init__.py | source:p/__init__.py
p/__init__.py;p/s5/__init__.py;p/s5/c.py;p/z.py | s5 | 2 | p/s5/c.py | source:p/s5/__init__.py | source:p/s5/__init__.py
p/__init__.py;p/s12/c.py;p/z.py | s12 | 1 | p/z.py | namespace | absent
p/__init__.py;p/s12/c.py;p/z.py | s12 | 2 | p/s12/c.py | namespace | absent
p/__init__.py;p/s20.py;p/s20/__init__.py;p/s20/c.py;p/z.py | p.s20.c | 0 | p/z.py | withheld | withheld
p/__init__.py;p/s20.py;p/s20/__init__.py;p/s20/c.py;p/z.py |  | 1 | p/s20/c.py | withheld | source:p/s20/__init__.py
p/__init__.py;p/s20.py;p/s20/__init__.py;p/s20/c.py;p/z.py | s20 | 2 | p/s20/c.py | withheld | absent
p/z.py | p | 0 | p/z.py | namespace | absent
p/s84.py->z.py;p/s84/__init__.py;p/s84/__init__.pyi;p/s84/c.py;p/z.py | p.s84 | 0 | p/z.py | withheld | absent
p/s144;p/s144.example.py;p/z.py | p.s144 | 0 | p/z.py | withheld | withheld
p/__init__.py=big;p/s67.py=latin;p/s67/__init__.py=big;p/s67/c.py;p/z.py | p.s67.c | 0 | p/z.py | withheld | withheld
p/__init__.py=big;p/s105.pyi;p/s105/__init__.py=big;p/s105/c.py;p/z.py | p.s105.c | 0 | p/z.py | withheld | source:p/s105/c.py
p/__init__.py=big;p/s147.json;p/s147.pyi;p/z.py | p.s147.c | 0 | p/z.py | withheld | absent
p/__init__.py=latin;p/s84.py->z.py;p/s84/__init__.py;p/s84/__init__.pyi;p/s84/c.py;p/z.py | p.s84 | 0 | p/z.py | withheld | withheld
p/__init__.cpython-312.pyc=bin;p/__init__.py;p/s126.cpython-312-darwin.so=bin;p/s126/__init__.py->c.py;p/s126/c.py;p/z.py | p.s126 | 0 | p/z.py | withheld | withheld
p/__init__.py;p/__init__.pyi;p/s39.py=rej;p/s39/__init__.py;p/s39/__init__.pyi;p/s39/c.py;p/z.py |  | 1 | p/s39/c.py | withheld | source:p/s39/__init__.py
p/__init__.py;p/__init__.pyi;p/s51.py=big;p/s51/__init__.py=rej;p/s51/c.py;p/z.py | p.s51 | 0 | p/z.py | withheld | absent
p/__init__.py;p/__init__.pyi;p/s132.pyc=bin;p/s132/c.py;p/z.py | p.s132 | 0 | p/z.py | withheld | withheld
p/__init__;p/__init__.py;p/s42.py=rej;p/s42/c.py;p/z.py |  | 1 | p/s42/c.py | withheld | absent
p/__init__;p/__init__.py;p/s53.py=big;p/s53/__init__.cpython-312.pyc=bin;p/s53/__init__.py;p/s53/c.py;p/z.py | s53 | 2 | p/s53/c.py | withheld | withheld
p/__init__;p/__init__.py;p/s57.py=big;p/s57/c.py;p/z.py | s57 | 2 | p/s57/c.py | withheld | source:p/s57.py
p/__init__.py->_t.py;p/_t.py;p/s120.pyi;p/s120/__init__.py;p/s120/__init__/c.py;p/s120/c.py;p/z.py | p.s120 | 0 | p/z.py | withheld | withheld
p.py;p/z.py |  | 1 | p/z.py | withheld | absent
p=>p_real;p/__init__.py;p/s36.py=rej;p/s36/__init__.py=rej;p/s36/c.py;p/z.py |  | 1 | p/s36/c.py | withheld | withheld
p.cpython-312-darwin.so=bin;p/z.py | p | 0 | p/z.py | withheld | withheld
p.json;p/s25.py;p/s25/__init__.py;p/s25/__init__/c.py;p/s25/c.py;p/z.py | p.s25 | 0 | p/z.py | withheld | absent
p/__init__.pyi;p/s34.example.py;p/s34.py;p/z.py | p.s34 | 0 | p/z.py | withheld | source:p/s34.py
p/__init__/c.py;p/s80.py->z.py;p/s80/__init__.py;p/s80/c.py;p/z.py |  | 1 | p/s80/c.py | withheld | source:p/s80/__init__.py
p/__init__;p/s33.json;p/s33.py;p/z.py | p.s33 | 0 | p/z.py | withheld | source:p/s33.py
p/__init__.py=unreadable;p/s67.py=latin;p/s67/__init__.py=big;p/s67/c.py;p/z.py | p.s67 | 0 | p/z.py | withheld | absent
p/__init__.py=unreadable;p/s70.py=latin;p/s70/__init__.py;p/s70/__init__/c.py;p/s70/c.py;p/z.py |  | 1 | p/s70/c.py | withheld | source:p/s70/__init__.py
p/__init__.py=unreadable;p/s138=>s138_real;p/s138.json;p/s138/__init__.py;p/s138/c.py;p/z.py | p.s138 | 0 | p/z.py | withheld | withheld
p/__init__.py;p/q/__init__.py;p/q/z.py | q | 2 | p/q/z.py | source:p/q/__init__.py | source:p/q/__init__.py
p/__init__.py;p/q/__init__.py;p/q/s12/c.py;p/q/z.py | q.s12 | 2 | p/q/z.py | namespace | absent
p/__init__.py;p/q/s5/__init__.py;p/q/s5/c.py;p/q/z.py | p.q.s5.c | 0 | p/q/z.py | source:p/q/s5/c.py | source:p/q/s5/c.py
p/__init__.py;p/q/s12/c.py;p/q/z.py | p.q.s12 | 0 | p/q/z.py | namespace | absent
p/q.py;p/q/z.py | p.q | 0 | p/q/z.py | withheld | source:p/q.py
p.py;p/__init__.py;p/q/__init__;p/q/z.py | p.q | 0 | p/q/z.py | withheld | withheld
p.py;p/q/__init__.cpython-312.pyc=bin;p/q/z.py |  | 1 | p/q/z.py | withheld | withheld
p.cpython-312-darwin.so=bin;p/__init__.py;p/q/__init__.pyi;p/q/z.py | q | 2 | p/q/z.py | withheld | withheld
p.pyi;p/__init__.py;p/q.json;p/q/s0.py;p/q/z.py | p.q.s0 | 0 | p/q/z.py | withheld | source:p/q/s0.py
p.pyi;p/__init__.py;p/q/__init__/c.py;p/q/s0.py;p/q/z.py | p.q.s0.c | 0 | p/q/z.py | withheld | withheld
p.pyi;p/__init__.py;p/q/__init__;p/q/z.py | p.q | 0 | p/q/z.py | withheld | absent
p.json;p/__init__.py;p/q.pyi;p/q/s0.py;p/q/z.py | p.q.s0 | 0 | p/q/z.py | withheld | source:p/q/s0.py
p.json;p/__init__.py;p/q.json;p/q/s0.py;p/q/z.py | p.q.s0.c | 0 | p/q/z.py | withheld | withheld
p.json;p/__init__.py;p/q/__init__.pyi;p/q/z.py | q | 2 | p/q/z.py | withheld | absent
p.example.py;p/__init__.py;p/q.py;p/q/__init__.py;p/q/z.py |  | 1 | p/q/z.py | withheld | source:p/q/__init__.py
p.example.py;p/__init__.py;p/q.pyi;p/q/s0.py;p/q/z.py | p.q.s0.c | 0 | p/q/z.py | withheld | withheld
p.example.py;p/__init__.py;p/q/__init__/c.py;p/q/s19.example.py;p/q/z.py | p.q.s19 | 0 | p/q/z.py | withheld | absent
p.pyi;p/q.py;p/q/__init__.py;p/q/z.py | p.q | 0 | p/q/z.py | withheld | absent
m.py;m/__init__.py=y = 1\\n;m/c.py=z = 1\\n | m | 0 | app.py | withheld | absent
m.py;m/__init__.py=y = 1\\n;m/c.py=z = 1\\n | m.c | 0 | app.py | withheld | withheld
flat__init__.py;flat__init__/child.py | flat__init__.child | 0 | app.py | withheld | withheld
flat__init__.py;flat__init__/child.py | flat__init__ | 0 | app.py | withheld | source:flat__init__.py
x__init__y/__init__.py;x__init__y/c.py | x__init__y.c | 0 | app.py | source:x__init__y/c.py | source:x__init__y/c.py
ok/__init__.py;ok/inner/child.py | ok.inner.child | 0 | app.py | source:ok/inner/child.py | source:ok/inner/child.py
ok/__init__.py;ok/inner/child.py | ok.inner | 0 | app.py | namespace | absent
low/__init__.py=a = 1\\nb = 2\\nc = 3\\nd = 4\\ne = 5\\nf = 6\\ng = (\\n;low/child.py;pkg/__init__.py=from m import a,\\n;pkg/child.py | pkg.child | 0 | app.py | withheld | withheld
leaf.py=from m import a,\\n | leaf | 0 | app.py | withheld | withheld
big/__init__.py=big;big/child.py | big.child | 0 | app.py | withheld | source:big/child.py
fastapi.py=big | fastapi | 0 | app.py | withheld | source:fastapi.py
link.py->real.py;linkdir->realdir;real.py;realdir/__init__.py | link | 0 | app.py | withheld | withheld
link.py->real.py;linkdir->realdir;real.py;realdir/__init__.py | real | 0 | app.py | source:real.py | source:real.py
.hidden/app.py;.hidden/pkg/__init__.py | pkg | 0 | app.py | absent | absent
.hidden/app.py;.hidden/pkg/__init__.py | pkg | 1 | .hidden/app.py | withheld | source:.hidden/pkg/__init__.py
fastapi/routing.py;ns/a.py | ns | 0 | app.py | namespace | absent
fastapi/routing.py;ns/a.py | ns.a | 0 | app.py | source:ns/a.py | source:ns/a.py
fastapi/routing.py;ns/a.py | fastapi | 0 | app.py | withheld | withheld
app/__init__.py;app/x.py;svc/app/__init__.py;svc/app/main.py;svc/app/x.py;svc/pyproject.toml=[project]\\n | app.x | 0 | svc/app/main.py | source:app/x.py | source:app/x.py
flat.py;flat/child.py | flat.child | 0 | app.py | withheld | withheld
Mod.py;Pkg/__init__.py | pkg | 0 | app.py | absent | absent
Mod.py;Pkg/__init__.py | Pkg | 0 | app.py | source:Pkg/__init__.py | source:Pkg/__init__.py
pkg/__init__.py;pkg/a.py;pkg/sub/__init__.py;pkg/sub/b.py;top.py |  | 1 | pkg/sub/b.py | source:pkg/sub/__init__.py | source:pkg/sub/__init__.py
pkg/__init__.py;pkg/a.py;pkg/sub/__init__.py;pkg/sub/b.py;top.py | top | 3 | pkg/sub/b.py | withheld | source:top.py
pkg/__init__.py;pkg/a.py;pkg/sub/__init__.py;pkg/sub/b.py;top.py | top | 4 | pkg/sub/b.py | withheld | withheld
pkg/__init__.py;pkg/a.py;pkg/sub/__init__.py;pkg/sub/b.py;top.py |  | 3 | pkg/sub/b.py | withheld | absent
pkg/__init__.py;pkg/a.py | pkg..a | 0 | app.py | withheld | absent
pkg/__init__.py;pkg/a.py |  | 0 | app.py | withheld | withheld
päkg/__init__.py;päkg/mod.py | päkg | 0 | app.py | withheld | source:päkg/__init__.py
pkg/__init__.py;pkg/sub=data\\n;pydantic=not a module\\n | pydantic | 0 | app.py | withheld | withheld
fastapi.cpython-312-darwin.so=bin;mod.cpython-312-darwin.so=bin;mod.py;pkg/__init__.cpython-312.pyc=bin;pkg/__init__.py | fastapi | 0 | app.py | withheld | withheld
server;server.py | server | 0 | app.py | withheld | withheld
pkg/__init__.py=from m import a,\\n;pkg/child.py | pkg..child | 0 | app.py | withheld | withheld
a/__init__.py;a/__init__/b.py;a/b.py | a.__init__.b | 0 | app.py | withheld | withheld
a/__init__.py;a/__init__/b.py;a/b.py | a.__init__ | 0 | app.py | withheld | source:a/__init__.py
pkg/__init__.py;pkg/__init__/child.py | pkg.__init__.child | 0 | app.py | withheld | withheld
release.v1/__init__.py;release.v1/app.py;release.v1/child.py;release/v1/__init__.py | child | 1 | release.v1/app.py | withheld | withheld
release.v1/__init__.py;release.v1/app.py;release.v1/child.py;release/v1/__init__.py |  | 1 | release.v1/app.py | withheld | source:release.v1/__init__.py
.shadow.so=bin;pkg/__init__.py;pkg/child.py | .pkg | 0 | app.py | withheld | withheld
.shadow.so=bin;pkg/__init__.py;pkg/child.py | pkg.child | 0 | app.py | source:pkg/child.py | source:pkg/child.py
.h.py;1a.py;Q.py;a.b.py;a__init__.py;build/__init__.py;m.py;vendor/__init__.py;z.py;ä.py | .h | 2 | z.py | withheld | withheld
.h.py;1a.py;Q.py;a.b.py;a__init__.py;build/__init__.py;m.py;vendor/__init__.py;z.py;ä.py | vendor | 2 | z.py | withheld | withheld
.h.py;1a.py;Q.py;a.b.py;a__init__.py;build/__init__.py;m.py;vendor/__init__.py;z.py;ä.py | build | 0 | z.py | withheld | source:build/__init__.py
.h.py;1a.py;Q.py;a.b.py;a__init__.py;build/__init__.py;m.py;vendor/__init__.py;z.py;ä.py | build | 2 | z.py | withheld | withheld
.h.py;1a.py;Q.py;a.b.py;a__init__.py;build/__init__.py;m.py;vendor/__init__.py;z.py;ä.py | m. | 0 | z.py | withheld | withheld
.h.py;1a.py;Q.py;a.b.py;a__init__.py;build/__init__.py;m.py;vendor/__init__.py;z.py;ä.py | __init__.m | 0 | z.py | withheld | absent
.h.py;1a.py;Q.py;a.b.py;a__init__.py;build/__init__.py;m.py;vendor/__init__.py;z.py;ä.py | __init__ | 1 | z.py | withheld | absent
.h.py;1a.py;Q.py;a.b.py;a__init__.py;build/__init__.py;m.py;vendor/__init__.py;z.py;ä.py | m. | 2 | z.py | withheld | withheld
.h.py;1a.py;Q.py;a.b.py;a__init__.py;build/__init__.py;m.py;vendor/__init__.py;z.py;ä.py | __init__ | 2 | z.py | withheld | withheld
p/.h.py;p/1a.py;p/Q.py;p/__init__.py;p/a.b.py;p/a__init__.py;p/build/__init__.py;p/m.py;p/vendor/__init__.py;p/z.py;p/ä.py | p.build | 0 | p/z.py | source:p/build/__init__.py | source:p/build/__init__.py
p/.h.py;p/1a.py;p/Q.py;p/__init__.py;p/a.b.py;p/a__init__.py;p/build/__init__.py;p/m.py;p/vendor/__init__.py;p/z.py;p/ä.py | p..m | 0 | p/z.py | withheld | absent
p/.h.py;p/1a.py;p/Q.py;p/__init__.py;p/a.b.py;p/a__init__.py;p/build/__init__.py;p/m.py;p/vendor/__init__.py;p/z.py;p/ä.py | __init__ | 1 | p/z.py | withheld | source:p/__init__.py
p/.h.py;p/1a.py;p/Q.py;p/__init__.py;p/a.b.py;p/a__init__.py;p/build/__init__.py;p/m.py;p/vendor/__init__.py;p/z.py;p/ä.py | m. | 2 | p/z.py | withheld | absent
p/.h.py;p/1a.py;p/Q.py;p/__init__.py;p/a.b.py;p/a__init__.py;p/build/__init__.py;p/m.py;p/vendor/__init__.py;p/z.py;p/ä.py | __init__ | 2 | p/z.py | withheld | absent
p/.h.py;p/1a.py;p/Q.py;p/a.b.py;p/a__init__.py;p/build/__init__.py;p/m.py;p/vendor/__init__.py;p/z.py;p/ä.py | p.__init__.m | 0 | p/z.py | withheld | absent
__init__/.h.py;__init__/1a.py;__init__/Q.py;__init__/__init__.py;__init__/a.b.py;__init__/a__init__.py;__init__/build/__init__.py;__init__/m.py;__init__/vendor/__init__.py;__init__/z.py;__init__/ä.py | __init__.__init__.m | 0 | __init__/z.py | withheld | withheld
__init__/.h.py;__init__/1a.py;__init__/Q.py;__init__/__init__.py;__init__/a.b.py;__init__/a__init__.py;__init__/build/__init__.py;__init__/m.py;__init__/vendor/__init__.py;__init__/z.py;__init__/ä.py | __init__ | 2 | __init__/z.py | withheld | source:__init__/__init__.py
a.b/.h.py;a.b/1a.py;a.b/Q.py;a.b/__init__.py;a.b/a.b.py;a.b/a__init__.py;a.b/build/__init__.py;a.b/m.py;a.b/vendor/__init__.py;a.b/z.py;a.b/ä.py | a.b.ä | 0 | a.b/z.py | withheld | absent
a.b/.h.py;a.b/1a.py;a.b/Q.py;a.b/__init__.py;a.b/a.b.py;a.b/a__init__.py;a.b/build/__init__.py;a.b/m.py;a.b/vendor/__init__.py;a.b/z.py;a.b/ä.py | a.b.1a | 0 | a.b/z.py | withheld | absent
a.b/.h.py;a.b/1a.py;a.b/Q.py;a.b/__init__.py;a.b/a.b.py;a.b/a__init__.py;a.b/build/__init__.py;a.b/m.py;a.b/vendor/__init__.py;a.b/z.py;a.b/ä.py | a.b.vendor | 0 | a.b/z.py | withheld | absent
a.b/.h.py;a.b/1a.py;a.b/Q.py;a.b/__init__.py;a.b/a.b.py;a.b/a__init__.py;a.b/build/__init__.py;a.b/m.py;a.b/vendor/__init__.py;a.b/z.py;a.b/ä.py | a.b.build | 0 | a.b/z.py | withheld | absent
a.b/.h.py;a.b/1a.py;a.b/Q.py;a.b/__init__.py;a.b/a.b.py;a.b/a__init__.py;a.b/build/__init__.py;a.b/m.py;a.b/vendor/__init__.py;a.b/z.py;a.b/ä.py | a.b.m. | 0 | a.b/z.py | withheld | absent
a.b/.h.py;a.b/1a.py;a.b/Q.py;a.b/__init__.py;a.b/a.b.py;a.b/a__init__.py;a.b/build/__init__.py;a.b/m.py;a.b/vendor/__init__.py;a.b/z.py;a.b/ä.py | a.b.m.__init__ | 0 | a.b/z.py | withheld | absent
a.b/.h.py;a.b/1a.py;a.b/Q.py;a.b/__init__.py;a.b/a.b.py;a.b/a__init__.py;a.b/build/__init__.py;a.b/m.py;a.b/vendor/__init__.py;a.b/z.py;a.b/ä.py | __init__ | 1 | a.b/z.py | withheld | withheld
a.b/.h.py;a.b/1a.py;a.b/Q.py;a.b/a.b.py;a.b/a__init__.py;a.b/build/__init__.py;a.b/m.py;a.b/vendor/__init__.py;a.b/z.py;a.b/ä.py | m. | 1 | a.b/z.py | withheld | absent
P/.h.py;P/1a.py;P/Q.py;P/a.b.py;P/a__init__.py;P/build/__init__.py;P/m.py;P/vendor/__init__.py;P/z.py;P/ä.py | P | 3 | P/z.py | withheld | withheld
.h/.h.py;.h/1a.py;.h/Q.py;.h/a.b.py;.h/a__init__.py;.h/build/__init__.py;.h/m.py;.h/vendor/__init__.py;.h/z.py;.h/ä.py | .h.1a | 3 | .h/z.py | withheld | withheld
fastapi/.h.py;fastapi/1a.py;fastapi/Q.py;fastapi/a.b.py;fastapi/a__init__.py;fastapi/build/__init__.py;fastapi/m.py;fastapi/vendor/__init__.py;fastapi/z.py;fastapi/ä.py | fastapi | 0 | fastapi/z.py | withheld | withheld
fastapi/.h.py;fastapi/1a.py;fastapi/Q.py;fastapi/a.b.py;fastapi/a__init__.py;fastapi/build/__init__.py;fastapi/m.py;fastapi/vendor/__init__.py;fastapi/z.py;fastapi/ä.py | fastapi..m | 0 | fastapi/z.py | withheld | withheld
p/__init__.py;p/p/.h.py;p/p/1a.py;p/p/Q.py;p/p/a.b.py;p/p/a__init__.py;p/p/build/__init__.py;p/p/m.py;p/p/vendor/__init__.py;p/p/z.py;p/p/ä.py | p.p.__init__.m | 0 | p/p/z.py | withheld | absent
p/__init__.py;p/ä/.h.py;p/ä/1a.py;p/ä/Q.py;p/ä/__init__.py;p/ä/a.b.py;p/ä/a__init__.py;p/ä/build/__init__.py;p/ä/m.py;p/ä/vendor/__init__.py;p/ä/z.py;p/ä/ä.py | p | 0 | p/ä/z.py | source:p/__init__.py | source:p/__init__.py
p/__init__.py;p/ä/.h.py;p/ä/1a.py;p/ä/Q.py;p/ä/a.b.py;p/ä/a__init__.py;p/ä/build/__init__.py;p/ä/m.py;p/ä/vendor/__init__.py;p/ä/z.py;p/ä/ä.py | p | 0 | p/ä/z.py | source:p/__init__.py | source:p/__init__.py
p/1a/.h.py;p/1a/1a.py;p/1a/Q.py;p/1a/__init__.py;p/1a/a.b.py;p/1a/a__init__.py;p/1a/build/__init__.py;p/1a/m.py;p/1a/vendor/__init__.py;p/1a/z.py;p/1a/ä.py;p/__init__.py | p.1a.m | 0 | p/1a/z.py | source:p/1a/m.py | source:p/1a/m.py
p/1a/.h.py;p/1a/1a.py;p/1a/Q.py;p/1a/__init__.py;p/1a/a.b.py;p/1a/a__init__.py;p/1a/build/__init__.py;p/1a/m.py;p/1a/vendor/__init__.py;p/1a/z.py;p/1a/ä.py;p/__init__.py | p.1a.m | 3 | p/1a/z.py | withheld | source:p/1a/m.py
p/1a/.h.py;p/1a/1a.py;p/1a/Q.py;p/1a/__init__.py;p/1a/a.b.py;p/1a/a__init__.py;p/1a/build/__init__.py;p/1a/m.py;p/1a/vendor/__init__.py;p/1a/z.py;p/1a/ä.py;p/__init__.py | P.1A.M | 0 | p/1a/z.py | absent | absent
p/1a/.h.py;p/1a/1a.py;p/1a/Q.py;p/1a/__init__.py;p/1a/a.b.py;p/1a/a__init__.py;p/1a/build/__init__.py;p/1a/m.py;p/1a/vendor/__init__.py;p/1a/z.py;p/1a/ä.py;p/__init__.py | p.1a.a.b | 0 | p/1a/z.py | withheld | absent
p/1a/.h.py;p/1a/1a.py;p/1a/Q.py;p/1a/__init__.py;p/1a/a.b.py;p/1a/a__init__.py;p/1a/build/__init__.py;p/1a/m.py;p/1a/vendor/__init__.py;p/1a/z.py;p/1a/ä.py;p/__init__.py | p.1a.m. | 0 | p/1a/z.py | withheld | withheld
p/1a/.h.py;p/1a/1a.py;p/1a/Q.py;p/1a/a.b.py;p/1a/a__init__.py;p/1a/build/__init__.py;p/1a/m.py;p/1a/vendor/__init__.py;p/1a/z.py;p/1a/ä.py;p/__init__.py |  | 1 | p/1a/z.py | namespace | absent
p/.h/.h.py;p/.h/1a.py;p/.h/Q.py;p/.h/a.b.py;p/.h/a__init__.py;p/.h/build/__init__.py;p/.h/m.py;p/.h/vendor/__init__.py;p/.h/z.py;p/.h/ä.py;p/__init__.py | p | 0 | p/.h/z.py | source:p/__init__.py | source:p/__init__.py
p/__init__.py;p/vendor/.h.py;p/vendor/1a.py;p/vendor/Q.py;p/vendor/__init__.py;p/vendor/a.b.py;p/vendor/a__init__.py;p/vendor/build/__init__.py;p/vendor/m.py;p/vendor/vendor/__init__.py;p/vendor/z.py;p/vendor/ä.py | p | 0 | p/vendor/z.py | source:p/__init__.py | source:p/__init__.py
p/__init__.py;p/vendor/.h.py;p/vendor/1a.py;p/vendor/Q.py;p/vendor/a.b.py;p/vendor/a__init__.py;p/vendor/build/__init__.py;p/vendor/m.py;p/vendor/vendor/__init__.py;p/vendor/z.py;p/vendor/ä.py | p | 0 | p/vendor/z.py | source:p/__init__.py | source:p/__init__.py
p/__init__.py;p/fastapi/.h.py;p/fastapi/1a.py;p/fastapi/Q.py;p/fastapi/a.b.py;p/fastapi/a__init__.py;p/fastapi/build/__init__.py;p/fastapi/m.py;p/fastapi/vendor/__init__.py;p/fastapi/z.py;p/fastapi/ä.py | p.fastapi.1a | 0 | p/fastapi/z.py | source:p/fastapi/1a.py | source:p/fastapi/1a.py
p/ä/.h.py;p/ä/1a.py;p/ä/Q.py;p/ä/__init__.py;p/ä/a.b.py;p/ä/a__init__.py;p/ä/build/__init__.py;p/ä/m.py;p/ä/vendor/__init__.py;p/ä/z.py;p/ä/ä.py | p | 0 | p/ä/z.py | namespace | absent
p/ä/.h.py;p/ä/1a.py;p/ä/Q.py;p/ä/a.b.py;p/ä/a__init__.py;p/ä/build/__init__.py;p/ä/m.py;p/ä/vendor/__init__.py;p/ä/z.py;p/ä/ä.py | p | 0 | p/ä/z.py | namespace | absent
p/P/.h.py;p/P/1a.py;p/P/Q.py;p/P/__init__.py;p/P/a.b.py;p/P/a__init__.py;p/P/build/__init__.py;p/P/m.py;p/P/vendor/__init__.py;p/P/z.py;p/P/ä.py | p | 0 | p/P/z.py | namespace | absent
p/1a/.h.py;p/1a/1a.py;p/1a/Q.py;p/1a/__init__.py;p/1a/a.b.py;p/1a/a__init__.py;p/1a/build/__init__.py;p/1a/m.py;p/1a/vendor/__init__.py;p/1a/z.py;p/1a/ä.py | p | 0 | p/1a/z.py | namespace | absent
p/1a/.h.py;p/1a/1a.py;p/1a/Q.py;p/1a/a.b.py;p/1a/a__init__.py;p/1a/build/__init__.py;p/1a/m.py;p/1a/vendor/__init__.py;p/1a/z.py;p/1a/ä.py | a__init__ | 1 | p/1a/z.py | source:p/1a/a__init__.py | source:p/1a/a__init__.py
p/1a/.h.py;p/1a/1a.py;p/1a/Q.py;p/1a/a.b.py;p/1a/a__init__.py;p/1a/build/__init__.py;p/1a/m.py;p/1a/vendor/__init__.py;p/1a/z.py;p/1a/ä.py | p.1a.ä | 0 | p/1a/z.py | withheld | source:p/1a/ä.py
p/1a/.h.py;p/1a/1a.py;p/1a/Q.py;p/1a/a.b.py;p/1a/a__init__.py;p/1a/build/__init__.py;p/1a/m.py;p/1a/vendor/__init__.py;p/1a/z.py;p/1a/ä.py | P.1A.q | 0 | p/1a/z.py | absent | absent
p/1a/.h.py;p/1a/1a.py;p/1a/Q.py;p/1a/a.b.py;p/1a/a__init__.py;p/1a/build/__init__.py;p/1a/m.py;p/1a/vendor/__init__.py;p/1a/z.py;p/1a/ä.py | .h | 1 | p/1a/z.py | withheld | absent
p/.h/.h.py;p/.h/1a.py;p/.h/Q.py;p/.h/__init__.py;p/.h/a.b.py;p/.h/a__init__.py;p/.h/build/__init__.py;p/.h/m.py;p/.h/vendor/__init__.py;p/.h/z.py;p/.h/ä.py | p | 0 | p/.h/z.py | namespace | absent
p/.h/.h.py;p/.h/1a.py;p/.h/Q.py;p/.h/a.b.py;p/.h/a__init__.py;p/.h/build/__init__.py;p/.h/m.py;p/.h/vendor/__init__.py;p/.h/z.py;p/.h/ä.py | p | 0 | p/.h/z.py | namespace | absent
p/vendor/.h.py;p/vendor/1a.py;p/vendor/Q.py;p/vendor/__init__.py;p/vendor/a.b.py;p/vendor/a__init__.py;p/vendor/build/__init__.py;p/vendor/m.py;p/vendor/vendor/__init__.py;p/vendor/z.py;p/vendor/ä.py | p | 0 | p/vendor/z.py | namespace | absent
p/vendor/.h.py;p/vendor/1a.py;p/vendor/Q.py;p/vendor/__init__.py;p/vendor/a.b.py;p/vendor/a__init__.py;p/vendor/build/__init__.py;p/vendor/m.py;p/vendor/vendor/__init__.py;p/vendor/z.py;p/vendor/ä.py | p.vendor.__init__.m | 0 | p/vendor/z.py | withheld | withheld
p/vendor/.h.py;p/vendor/1a.py;p/vendor/Q.py;p/vendor/a.b.py;p/vendor/a__init__.py;p/vendor/build/__init__.py;p/vendor/m.py;p/vendor/vendor/__init__.py;p/vendor/z.py;p/vendor/ä.py | p | 0 | p/vendor/z.py | namespace | absent
p/fastapi/.h.py;p/fastapi/1a.py;p/fastapi/Q.py;p/fastapi/__init__.py;p/fastapi/a.b.py;p/fastapi/a__init__.py;p/fastapi/build/__init__.py;p/fastapi/m.py;p/fastapi/vendor/__init__.py;p/fastapi/z.py;p/fastapi/ä.py | p | 0 | p/fastapi/z.py | namespace | absent
a__init__/__init__.py;a__init__/a.b/.h.py;a__init__/a.b/1a.py;a__init__/a.b/Q.py;a__init__/a.b/__init__.py;a__init__/a.b/a.b.py;a__init__/a.b/a__init__.py;a__init__/a.b/build/__init__.py;a__init__/a.b/m.py;a__init__/a.b/vendor/__init__.py;a__init__/a.b/z.py;a__init__/a.b/ä.py | a__init__ | 0 | a__init__/a.b/z.py | source:a__init__/__init__.py | source:a__init__/__init__.py
a__init__/__init__.py;a__init__/a.b/.h.py;a__init__/a.b/1a.py;a__init__/a.b/Q.py;a__init__/a.b/__init__.py;a__init__/a.b/a.b.py;a__init__/a.b/a__init__.py;a__init__/a.b/build/__init__.py;a__init__/a.b/m.py;a__init__/a.b/vendor/__init__.py;a__init__/a.b/z.py;a__init__/a.b/ä.py |  | 1 | a__init__/a.b/z.py | withheld | source:a__init__/a.b/__init__.py
a__init__/__init__.py;a__init__/a.b/.h.py;a__init__/a.b/1a.py;a__init__/a.b/Q.py;a__init__/a.b/__init__.py;a__init__/a.b/a.b.py;a__init__/a.b/a__init__.py;a__init__/a.b/build/__init__.py;a__init__/a.b/m.py;a__init__/a.b/vendor/__init__.py;a__init__/a.b/z.py;a__init__/a.b/ä.py | a.b.m | 2 | a__init__/a.b/z.py | withheld | absent
a__init__/__init__.py;a__init__/a.b/.h.py;a__init__/a.b/1a.py;a__init__/a.b/Q.py;a__init__/a.b/__init__.py;a__init__/a.b/a.b.py;a__init__/a.b/a__init__.py;a__init__/a.b/build/__init__.py;a__init__/a.b/m.py;a__init__/a.b/vendor/__init__.py;a__init__/a.b/z.py;a__init__/a.b/ä.py | A__INIT__.A.B.M | 0 | a__init__/a.b/z.py | absent | absent
a__init__/__init__.py;a__init__/fastapi/.h.py;a__init__/fastapi/1a.py;a__init__/fastapi/Q.py;a__init__/fastapi/a.b.py;a__init__/fastapi/a__init__.py;a__init__/fastapi/build/__init__.py;a__init__/fastapi/m.py;a__init__/fastapi/vendor/__init__.py;a__init__/fastapi/z.py;a__init__/fastapi/ä.py | fastapi | 2 | a__init__/fastapi/z.py | namespace | absent
a__init__/a.b/.h.py;a__init__/a.b/1a.py;a__init__/a.b/Q.py;a__init__/a.b/__init__.py;a__init__/a.b/a.b.py;a__init__/a.b/a__init__.py;a__init__/a.b/build/__init__.py;a__init__/a.b/m.py;a__init__/a.b/vendor/__init__.py;a__init__/a.b/z.py;a__init__/a.b/ä.py | a__init__ | 0 | a__init__/a.b/z.py | namespace | absent
a__init__/a.b/.h.py;a__init__/a.b/1a.py;a__init__/a.b/Q.py;a__init__/a.b/a.b.py;a__init__/a.b/a__init__.py;a__init__/a.b/build/__init__.py;a__init__/a.b/m.py;a__init__/a.b/vendor/__init__.py;a__init__/a.b/z.py;a__init__/a.b/ä.py | A__INIT__.A.B.M | 0 | a__init__/a.b/z.py | absent | absent
a__init__/a.b/.h.py;a__init__/a.b/1a.py;a__init__/a.b/Q.py;a__init__/a.b/a.b.py;a__init__/a.b/a__init__.py;a__init__/a.b/build/__init__.py;a__init__/a.b/m.py;a__init__/a.b/vendor/__init__.py;a__init__/a.b/z.py;a__init__/a.b/ä.py | a__init__ | 1 | a__init__/a.b/z.py | withheld | source:a__init__/a.b/a__init__.py
a__init__/a.b/.h.py;a__init__/a.b/1a.py;a__init__/a.b/Q.py;a__init__/a.b/a.b.py;a__init__/a.b/a__init__.py;a__init__/a.b/build/__init__.py;a__init__/a.b/m.py;a__init__/a.b/vendor/__init__.py;a__init__/a.b/z.py;a__init__/a.b/ä.py | a__init__.a.b.a__init__ | 3 | a__init__/a.b/z.py | withheld | absent
a__init__/P/.h.py;a__init__/P/1a.py;a__init__/P/Q.py;a__init__/P/a.b.py;a__init__/P/a__init__.py;a__init__/P/build/__init__.py;a__init__/P/m.py;a__init__/P/vendor/__init__.py;a__init__/P/z.py;a__init__/P/ä.py | P.Q | 2 | a__init__/P/z.py | source:a__init__/P/Q.py | source:a__init__/P/Q.py
a__init__/vendor/.h.py;a__init__/vendor/1a.py;a__init__/vendor/Q.py;a__init__/vendor/a.b.py;a__init__/vendor/a__init__.py;a__init__/vendor/build/__init__.py;a__init__/vendor/m.py;a__init__/vendor/vendor/__init__.py;a__init__/vendor/z.py;a__init__/vendor/ä.py | a__init__.vendor.m.__init__ | 0 | a__init__/vendor/z.py | withheld | withheld
__init__/__init__.py;__init__/__init__/.h.py;__init__/__init__/1a.py;__init__/__init__/Q.py;__init__/__init__/a.b.py;__init__/__init__/a__init__.py;__init__/__init__/build/__init__.py;__init__/__init__/m.py;__init__/__init__/vendor/__init__.py;__init__/__init__/z.py;__init__/__init__/ä.py | __init__.__init__.a.b | 0 | __init__/__init__/z.py | withheld | withheld
__init__/.h/.h.py;__init__/.h/1a.py;__init__/.h/Q.py;__init__/.h/__init__.py;__init__/.h/a.b.py;__init__/.h/a__init__.py;__init__/.h/build/__init__.py;__init__/.h/m.py;__init__/.h/vendor/__init__.py;__init__/.h/z.py;__init__/.h/ä.py;__init__/__init__.py | __init__ | 0 | __init__/.h/z.py | withheld | source:__init__/__init__.py
__init__/.h/.h.py;__init__/.h/1a.py;__init__/.h/Q.py;__init__/.h/__init__.py;__init__/.h/a.b.py;__init__/.h/a__init__.py;__init__/.h/build/__init__.py;__init__/.h/m.py;__init__/.h/vendor/__init__.py;__init__/.h/z.py;__init__/.h/ä.py;__init__/__init__.py | __INIT__..H.q | 0 | __init__/.h/z.py | withheld | absent
__init__/__init__.py;__init__/vendor/.h.py;__init__/vendor/1a.py;__init__/vendor/Q.py;__init__/vendor/__init__.py;__init__/vendor/a.b.py;__init__/vendor/a__init__.py;__init__/vendor/build/__init__.py;__init__/vendor/m.py;__init__/vendor/vendor/__init__.py;__init__/vendor/z.py;__init__/vendor/ä.py | __INIT__.VENDOR.M | 0 | __init__/vendor/z.py | absent | absent
__init__/.h/.h.py;__init__/.h/1a.py;__init__/.h/Q.py;__init__/.h/a.b.py;__init__/.h/a__init__.py;__init__/.h/build/__init__.py;__init__/.h/m.py;__init__/.h/vendor/__init__.py;__init__/.h/z.py;__init__/.h/ä.py | __init__ | 0 | __init__/.h/z.py | withheld | absent
__init__/vendor/.h.py;__init__/vendor/1a.py;__init__/vendor/Q.py;__init__/vendor/a.b.py;__init__/vendor/a__init__.py;__init__/vendor/build/__init__.py;__init__/vendor/m.py;__init__/vendor/vendor/__init__.py;__init__/vendor/z.py;__init__/vendor/ä.py | __INIT__.VENDOR.M | 0 | __init__/vendor/z.py | absent | absent
a.b/1a/.h.py;a.b/1a/1a.py;a.b/1a/Q.py;a.b/1a/a.b.py;a.b/1a/a__init__.py;a.b/1a/build/__init__.py;a.b/1a/m.py;a.b/1a/vendor/__init__.py;a.b/1a/z.py;a.b/1a/ä.py;a.b/__init__.py | a__init__ | 1 | a.b/1a/z.py | withheld | withheld
a.b/a__init__/.h.py;a.b/a__init__/1a.py;a.b/a__init__/Q.py;a.b/a__init__/__init__.py;a.b/a__init__/a.b.py;a.b/a__init__/a__init__.py;a.b/a__init__/build/__init__.py;a.b/a__init__/m.py;a.b/a__init__/vendor/__init__.py;a.b/a__init__/z.py;a.b/a__init__/ä.py | a__init__.ä | 2 | a.b/a__init__/z.py | withheld | withheld
ä/__init__.py;ä/vendor/.h.py;ä/vendor/1a.py;ä/vendor/Q.py;ä/vendor/__init__.py;ä/vendor/a.b.py;ä/vendor/a__init__.py;ä/vendor/build/__init__.py;ä/vendor/m.py;ä/vendor/vendor/__init__.py;ä/vendor/z.py;ä/vendor/ä.py | vendor | 2 | ä/vendor/z.py | withheld | source:ä/vendor/__init__.py
ä/__init__.py;ä/vendor/.h.py;ä/vendor/1a.py;ä/vendor/Q.py;ä/vendor/__init__.py;ä/vendor/a.b.py;ä/vendor/a__init__.py;ä/vendor/build/__init__.py;ä/vendor/m.py;ä/vendor/vendor/__init__.py;ä/vendor/z.py;ä/vendor/ä.py | ä.vendor..m | 0 | ä/vendor/z.py | withheld | absent
ä/__init__.py;ä/fastapi/.h.py;ä/fastapi/1a.py;ä/fastapi/Q.py;ä/fastapi/__init__.py;ä/fastapi/a.b.py;ä/fastapi/a__init__.py;ä/fastapi/build/__init__.py;ä/fastapi/m.py;ä/fastapi/vendor/__init__.py;ä/fastapi/z.py;ä/fastapi/ä.py | ä.__init__.fastapi.m | 0 | ä/fastapi/z.py | withheld | withheld
ä/P/.h.py;ä/P/1a.py;ä/P/Q.py;ä/P/__init__.py;ä/P/a.b.py;ä/P/a__init__.py;ä/P/build/__init__.py;ä/P/m.py;ä/P/vendor/__init__.py;ä/P/z.py;ä/P/ä.py | m. | 1 | ä/P/z.py | withheld | withheld
ä/vendor/.h.py;ä/vendor/1a.py;ä/vendor/Q.py;ä/vendor/a.b.py;ä/vendor/a__init__.py;ä/vendor/build/__init__.py;ä/vendor/m.py;ä/vendor/vendor/__init__.py;ä/vendor/z.py;ä/vendor/ä.py |  | 1 | ä/vendor/z.py | withheld | absent
ä/vendor/.h.py;ä/vendor/1a.py;ä/vendor/Q.py;ä/vendor/a.b.py;ä/vendor/a__init__.py;ä/vendor/build/__init__.py;ä/vendor/m.py;ä/vendor/vendor/__init__.py;ä/vendor/z.py;ä/vendor/ä.py | ä.vendor.1a | 0 | ä/vendor/z.py | withheld | source:ä/vendor/1a.py
P/__init__.py;P/a.b/.h.py;P/a.b/1a.py;P/a.b/Q.py;P/a.b/a.b.py;P/a.b/a__init__.py;P/a.b/build/__init__.py;P/a.b/m.py;P/a.b/vendor/__init__.py;P/a.b/z.py;P/a.b/ä.py | P | 0 | P/a.b/z.py | source:P/__init__.py | source:P/__init__.py
P/__init__.py;P/fastapi/.h.py;P/fastapi/1a.py;P/fastapi/Q.py;P/fastapi/__init__.py;P/fastapi/a.b.py;P/fastapi/a__init__.py;P/fastapi/build/__init__.py;P/fastapi/m.py;P/fastapi/vendor/__init__.py;P/fastapi/z.py;P/fastapi/ä.py | P.fastapi | 3 | P/fastapi/z.py | withheld | source:P/fastapi/__init__.py
P/__init__.py;P/fastapi/.h.py;P/fastapi/1a.py;P/fastapi/Q.py;P/fastapi/__init__.py;P/fastapi/a.b.py;P/fastapi/a__init__.py;P/fastapi/build/__init__.py;P/fastapi/m.py;P/fastapi/vendor/__init__.py;P/fastapi/z.py;P/fastapi/ä.py | p.FASTAPI.M | 0 | P/fastapi/z.py | absent | absent
P/__init__.py;P/fastapi/.h.py;P/fastapi/1a.py;P/fastapi/Q.py;P/fastapi/__init__.py;P/fastapi/a.b.py;P/fastapi/a__init__.py;P/fastapi/build/__init__.py;P/fastapi/m.py;P/fastapi/vendor/__init__.py;P/fastapi/z.py;P/fastapi/ä.py | .P.fastapi.m | 0 | P/fastapi/z.py | withheld | absent
P/a.b/.h.py;P/a.b/1a.py;P/a.b/Q.py;P/a.b/a.b.py;P/a.b/a__init__.py;P/a.b/build/__init__.py;P/a.b/m.py;P/a.b/vendor/__init__.py;P/a.b/z.py;P/a.b/ä.py | P | 0 | P/a.b/z.py | namespace | absent
P/fastapi/.h.py;P/fastapi/1a.py;P/fastapi/Q.py;P/fastapi/a.b.py;P/fastapi/a__init__.py;P/fastapi/build/__init__.py;P/fastapi/m.py;P/fastapi/vendor/__init__.py;P/fastapi/z.py;P/fastapi/ä.py | P.fastapi | 3 | P/fastapi/z.py | withheld | absent
P/fastapi/.h.py;P/fastapi/1a.py;P/fastapi/Q.py;P/fastapi/a.b.py;P/fastapi/a__init__.py;P/fastapi/build/__init__.py;P/fastapi/m.py;P/fastapi/vendor/__init__.py;P/fastapi/z.py;P/fastapi/ä.py | p.FASTAPI.M | 0 | P/fastapi/z.py | absent | absent
P/fastapi/.h.py;P/fastapi/1a.py;P/fastapi/Q.py;P/fastapi/a.b.py;P/fastapi/a__init__.py;P/fastapi/build/__init__.py;P/fastapi/m.py;P/fastapi/vendor/__init__.py;P/fastapi/z.py;P/fastapi/ä.py | P.fastapi.vendor | 0 | P/fastapi/z.py | withheld | source:P/fastapi/vendor/__init__.py
.h/__init__/.h.py;.h/__init__/1a.py;.h/__init__/Q.py;.h/__init__/a.b.py;.h/__init__/a__init__.py;.h/__init__/build/__init__.py;.h/__init__/m.py;.h/__init__/vendor/__init__.py;.h/__init__/z.py;.h/__init__/ä.py | __init__.Q | 2 | .h/__init__/z.py | withheld | source:.h/__init__/Q.py
fastapi/.h/.h.py;fastapi/.h/1a.py;fastapi/.h/Q.py;fastapi/.h/__init__.py;fastapi/.h/a.b.py;fastapi/.h/a__init__.py;fastapi/.h/build/__init__.py;fastapi/.h/m.py;fastapi/.h/vendor/__init__.py;fastapi/.h/z.py;fastapi/.h/ä.py;fastapi/__init__.py | fastapi | 0 | fastapi/.h/z.py | source:fastapi/__init__.py | source:fastapi/__init__.py
fastapi/.h/.h.py;fastapi/.h/1a.py;fastapi/.h/Q.py;fastapi/.h/__init__.py;fastapi/.h/a.b.py;fastapi/.h/a__init__.py;fastapi/.h/build/__init__.py;fastapi/.h/m.py;fastapi/.h/vendor/__init__.py;fastapi/.h/z.py;fastapi/.h/ä.py | fastapi..h.Q | 0 | fastapi/.h/z.py | withheld | withheld
p/__init__.py;p/c.py;p/z.py;top.py;z.py | p.c | 0 | z.py | source:p/c.py | source:p/c.py
p/__init__.py;p/c.py;p/z.py;top.py;z.py | p..c | 0 | z.py | withheld | absent
p/__init__.py;p/c.py;p/z.py;top.py;z.py | p.c. | 0 | z.py | withheld | withheld
p/__init__.py;p/c.py;p/z.py;top.py;z.py | p. | 0 | z.py | withheld | absent
p/__init__.py;p/c.py;p/z.py;top.py;z.py | .p | 0 | z.py | withheld | absent
p/__init__.py;p/c.py;p/z.py;top.py;z.py | p.__init__.c | 0 | z.py | withheld | withheld
p/__init__.py;p/c.py;p/z.py;top.py;z.py |  | 2 | p/z.py | withheld | absent
p/__init__.py;p/c.py;p/z.py;top.py;z.py | p.c | 2 | p/z.py | withheld | source:p/c.py
p/__init__.py;p/c.py;p/z.py;top.py;z.py |  | 1 | z.py | withheld | absent
p/__init__.py;p/c.py;p/z.py;top.py;z.py | top | 1 | z.py | withheld | source:top.py
p/__init__.py;p/c.py;p/z.py;top.py;z.py | p.c | 1 | z.py | withheld | source:p/c.py
p/__init__.py;p/c.py;p/z.py;top.py;z.py | c. | 1 | p/z.py | withheld | withheld
p/__init__.py;p/c.py;p/z.py;top.py;z.py | top | 3 | p/z.py | withheld | withheld
.shadow.so=bin;p/__init__.py;p/c.py;p/z.py;top.py;z.py | .p.c | 0 | z.py | withheld | withheld
.shadow.so=bin;p/__init__.py;p/c.py;p/z.py;top.py;z.py | .p | 0 | z.py | withheld | withheld
.shadow.so=bin;p/__init__.py;p/c.py;p/z.py;top.py;z.py | .. | 0 | z.py | withheld | withheld
.shadow.so=bin;p/__init__.py;p/c.py;p/z.py;top.py;z.py |  | 1 | p/z.py | source:p/__init__.py | source:p/__init__.py
.shadow.so=bin;p/__init__.py;p/c.py;p/z.py;top.py;z.py |  | 2 | p/z.py | withheld | withheld
.shadow.so=bin;p/__init__.py;p/c.py;p/z.py;top.py;z.py |  | 1 | z.py | withheld | withheld
.shadow.so=bin;p/__init__.py;p/c.py;p/z.py;top.py;z.py | .c | 1 | p/z.py | withheld | absent
__init__.py;p/__init__.py;p/c.py;p/z.py;top.py;z.py | __init__ | 0 | z.py | withheld | source:__init__.py
__init__.py;p/__init__.py;p/c.py;p/z.py;top.py;z.py | .. | 0 | z.py | withheld | absent
__init__.py;p/__init__.py;p/c.py;p/z.py;top.py;z.py | c | 1 | p/z.py | source:p/c.py | source:p/c.py
__init__.py;p/__init__.py;p/c.py;p/z.py;top.py;z.py |  | 2 | p/z.py | withheld | source:__init__.py
__init__.py;p/__init__.py;p/c.py;p/z.py;top.py;z.py |  | 1 | z.py | withheld | source:__init__.py
__init__.py=rej;p/__init__.py;p/c.py;p/z.py;top.py;z.py | p.c | 0 | z.py | source:p/c.py | source:p/c.py
__init__.py=rej;p/__init__.py;p/c.py;p/z.py;top.py;z.py |  | 0 | z.py | withheld | withheld
__init__.py=rej;p/__init__.py;p/c.py;p/z.py;top.py;z.py | p.__init__ | 0 | z.py | withheld | source:p/__init__.py
__init__.py=rej;p/__init__.py;p/c.py;p/z.py;top.py;z.py | __init__ | 0 | z.py | withheld | withheld
__init__.py=rej;p/__init__.py;p/c.py;p/z.py;top.py;z.py | . | 0 | z.py | withheld | absent
.pyc=bin;p/__init__.py;p/c.py;p/z.py;top.py;z.py | p.c | 0 | z.py | source:p/c.py | source:p/c.py
.pyc=bin;p/__init__.py;p/c.py;p/z.py;top.py;z.py | __init__ | 0 | z.py | withheld | absent
.pyc=bin;p/__init__.py;p/c.py;p/z.py;top.py;z.py | . | 0 | z.py | withheld | withheld
p/__init__.py=rej;p/c.py;p/z.py;top.py;z.py | p.c | 0 | z.py | withheld | withheld
p/__init__.py=rej;p/c.py;p/z.py;top.py;z.py | p..c | 0 | z.py | withheld | withheld
p/__init__.py=rej;p/c.py;p/z.py;top.py;z.py | .p.c | 0 | z.py | withheld | absent
p/__init__.py=rej;p/c.py;p/z.py;top.py;z.py | p. | 0 | z.py | withheld | withheld
p/__init__.py=rej;p/c.py;p/z.py;top.py;z.py | p.__init__ | 0 | z.py | withheld | withheld
p/__init__.py=rej;p/c.py;p/z.py;top.py;z.py | c | 1 | p/z.py | withheld | withheld
p/__init__.py=rej;p/c.py;p/z.py;top.py;z.py | top | 2 | p/z.py | withheld | source:top.py
p/__init__.py=rej;p/c.py;p/z.py;top.py;z.py | p.c | 2 | p/z.py | withheld | withheld
p/__init__.py=rej;p/c.py;p/z.py;top.py;z.py | p.c | 1 | z.py | withheld | withheld
__init__.py;p/__init__.py=rej;p/c.py;p/z.py;top.py;z.py | .c | 1 | p/z.py | withheld | withheld
.shadow.so=bin;p/__init__.py=big;p/c.py;p/z.py;top.py;z.py | c | 1 | p/z.py | withheld | source:p/c.py
.pyc=bin;p/__init__.py=big;p/c.py;p/z.py;top.py;z.py | p.c | 0 | z.py | withheld | source:p/c.py
p/c.py;p/z.py;top.py;z.py | p.__init__.c | 0 | z.py | withheld | absent
p/c.py;p/z.py;top.py;z.py | p.__init__ | 0 | z.py | withheld | absent
p/c.py;p/z.py;top.py;z.py |  | 1 | p/z.py | namespace | absent
.shadow.so=bin;p/c.py;p/z.py;top.py;z.py |  | 1 | p/z.py | namespace | absent
__init__.py;p/c.py;p/z.py;top.py;z.py |  | 1 | p/z.py | namespace | absent
__init__.py=rej;p/c.py;p/z.py;top.py;z.py |  | 1 | p/z.py | namespace | absent
.pyc=bin;p/c.py;p/z.py;top.py;z.py |  | 1 | p/z.py | namespace | absent
app/__init__.py;app/other.py;app/x.py;svc/app/__init__.py;svc/app/other.py;svc/main.py;svc/pyproject.toml | app.x | 0 | svc/main.py | source:app/x.py | source:app/x.py
app/__init__.py;app/other.py;svc/app/__init__.py;svc/app/other.py;svc/app/x.py;svc/main.py;svc/pyproject.toml | app.x | 0 | svc/main.py | absent | absent
app/other.py;app/x.py;svc/app/__init__.py;svc/app/other.py;svc/main.py;svc/pyproject.toml | app | 0 | svc/main.py | namespace | absent
app/other.py;svc/app/__init__.py;svc/app/other.py;svc/app/x.py;svc/main.py;svc/setup.cfg | app.x | 0 | svc/main.py | absent | absent
app/other.py;app/x.py;svc/app/other.py;svc/app/x.py;svc/main.py;svc/setup.cfg | app | 0 | svc/main.py | namespace | absent
app/other.py;app/x.py;svc/app/other.py;svc/app/x.py;svc/main.py;svc/setup.cfg | app.other | 0 | svc/main.py | source:app/other.py | source:app/other.py
app/__init__.py;app/other.py;svc/app/__init__.py;svc/app/other.py;svc/app/x.py;svc/main.py;svc/requirements.txt | app | 0 | svc/main.py | source:app/__init__.py | source:app/__init__.py
app/other.py;svc/app/__init__.py;svc/app/other.py;svc/app/x.py;svc/main.py;svc/requirements.txt | app | 0 | svc/main.py | namespace | absent
svc/app/other.py;svc/app/x.py;svc/main.py;svc/requirements.txt | app | 0 | svc/main.py | absent | absent
app/__init__.py;app/other.py;app/x.py;svc/pyproject.toml;svc/src/main.py | app.x | 0 | svc/src/main.py | source:app/x.py | source:app/x.py
app/other.py;app/x.py;svc/pyproject.toml;svc/src/main.py | app | 0 | svc/src/main.py | namespace | absent
svc/pyproject.toml;svc/src/app/__init__.py;svc/src/app/other.py;svc/src/app/x.py;svc/src/main.py | app.other | 0 | svc/src/main.py | absent | absent
p/.shadow.so=bin;p/__init__.py;p/app.py;p/child.py | p.child | 0 | app.py | withheld | withheld
q/__init__.py;q/p/.shadow.so=bin;q/p/__init__.py;q/p/app.py;q/p/child.py | q.p.child | 0 | app.py | withheld | withheld
p/.shadow.so=bin;p/app.py;p/child.py | p.child | 0 | app.py | withheld | withheld
q/__init__.py;q/p/.shadow.so=bin;q/p/app.py;q/p/child.py | q.p.child | 0 | app.py | withheld | withheld
p/.shadow.pyd=bin;p/__init__.py;p/app.py;p/child.py | p.child | 0 | app.py | withheld | withheld
q/__init__.py;q/p/.shadow.pyd=bin;q/p/__init__.py;q/p/app.py;q/p/child.py | q.p.child | 0 | app.py | withheld | withheld
p/.shadow.pyd=bin;p/app.py;p/child.py | p.child | 0 | app.py | withheld | withheld
q/__init__.py;q/p/.shadow.pyd=bin;q/p/app.py;q/p/child.py | q.p.child | 0 | app.py | withheld | withheld
p/.shadow.pyc=bin;p/__init__.py;p/app.py;p/child.py | p.child | 0 | app.py | withheld | withheld
q/__init__.py;q/p/.shadow.pyc=bin;q/p/__init__.py;q/p/app.py;q/p/child.py | q.p.child | 0 | app.py | withheld | withheld
p/.shadow.pyc=bin;p/app.py;p/child.py | p.child | 0 | app.py | withheld | withheld
q/__init__.py;q/p/.shadow.pyc=bin;q/p/app.py;q/p/child.py | q.p.child | 0 | app.py | withheld | withheld
q/.x.so=bin;q/__init__.py;q/p/__init__.py;q/p/app.py;q/p/child.py | q.p.child | 0 | app.py | withheld | withheld
q/.x.so=bin;q/p/__init__.py;q/p/app.py;q/p/child.py | q.p.child | 0 | app.py | withheld | withheld
q/.x.pyd=bin;q/__init__.py;q/p/__init__.py;q/p/app.py;q/p/child.py | q.p.child | 0 | app.py | withheld | withheld
q/.x.pyd=bin;q/p/__init__.py;q/p/app.py;q/p/child.py | q.p.child | 0 | app.py | withheld | withheld
q/.x.pyc=bin;q/__init__.py;q/p/__init__.py;q/p/app.py;q/p/child.py | q.p.child | 0 | app.py | withheld | withheld
q/.x.pyc=bin;q/p/__init__.py;q/p/app.py;q/p/child.py | q.p.child | 0 | app.py | withheld | withheld
p/.a.b.so=bin;p/__init__.py;p/app.py;p/child.py | p.child | 0 | app.py | withheld | withheld
p/..pyc=bin;p/__init__.py;p/app.py;p/child.py | p.child | 0 | app.py | withheld | withheld
p/.cpython-313.pyd=bin;p/__init__.py;p/app.py;p/child.py | p.child | 0 | app.py | withheld | withheld
p/__init__.py;p/__init__/.x.so=bin;p/app.py;p/child.py | p.child | 0 | app.py | withheld | withheld
p/__init__.cpython-313.pyc=bin;p/__init__.py;p/app.py;p/child.py | p.child | 0 | app.py | withheld | withheld
p/__init__.py;p/app.py;p/child.cpython-313.so=bin;p/child.py | p.child | 0 | app.py | withheld | withheld
p/__init__.py;p/app.py;p/child.cpython-313.so=bin;p/child.py | p | 0 | app.py | source:p/__init__.py | source:p/__init__.py
p/__init__.py;p/app.py;p/child/.x.so=bin;p/child/__init__.py | p.child | 0 | app.py | withheld | withheld
p/__init__.py;p/app.py;p/child/.x.so=bin;p/child/__init__.py | p | 0 | app.py | source:p/__init__.py | source:p/__init__.py
.root.so=bin;p/__init__.py;p/app.py;p/child.py | p.child | 0 | app.py | source:p/child.py | source:p/child.py
p/.shadow.py=bin;p/__init__.py;p/app.py;p/child.py | p.child | 0 | app.py | source:p/child.py | source:p/child.py
p/.upper.SO=bin;p/__init__.py;p/app.py;p/child.py | p.child | 0 | app.py | source:p/child.py | source:p/child.py
p/.hidden/x.so=bin;p/__init__.py;p/app.py;p/child.py | p.child | 0 | app.py | source:p/child.py | source:p/child.py
p/.x.so.txt=bin;p/__init__.py;p/app.py;p/child.py | p.child | 0 | app.py | source:p/child.py | source:p/child.py
p/__init__.py;p/app.py;p/child.py;p/other.so=bin | p.child | 0 | app.py | source:p/child.py | source:p/child.py
p/.git=gitfile;p/__init__.py;p/app.py;p/child.py | p.child | 0 | app.py | withheld | withheld
p/.git=gitfile;p/app.py;p/child.py | p.child | 0 | app.py | withheld | withheld
q/__init__.py;q/p/.git=gitfile;q/p/__init__.py;q/p/app.py;q/p/child.py | q.p.child | 0 | app.py | withheld | withheld
p=dir | p.child | 0 | app.py | absent | withheld
p=dir | p | 0 | app.py | namespace | withheld
m.py/.git=gitfile;m.py/x.txt | m | 0 | app.py | withheld | withheld
p/__init__.py/.git=gitfile;p/__init__.py/a.txt;p/child.py | p.child | 0 | app.py | withheld | withheld
p/.x.so/.git=gitfile;p/.x.so/a.txt;p/__init__.py;p/child.py | p.child | 0 | app.py | withheld | withheld
fastapi/.git=gitfile;fastapi/x.py | fastapi | 0 | app.py | withheld | withheld
p/.so=bin;p/__init__.py;p/child.py | p.child | 0 | app.py | withheld | withheld
p/..pyc=bin;p/__init__.py;p/child.py | p.child | 0 | app.py | withheld | withheld
p/.x.y.pyd=bin;p/__init__.py;p/child.py | p.child | 0 | app.py | withheld | withheld
p/.x.so->child.py;p/__init__.py;p/child.py | p.child | 0 | app.py | withheld | withheld
p/.x.SO=bin;p/__init__.py;p/child.py | p.child | 0 | app.py | source:p/child.py | source:p/child.py
a/__init__.py;a/b/__init__.py;a/b/p/.x.so=bin;a/b/p/__init__.py;a/b/p/child.py | a.b.p.child | 0 | app.py | withheld | withheld
p/__init__.py;p/s/.x.so=bin;p/s/c.py | p.s.c | 0 | app.py | withheld | withheld
p/__init__.py;p/s/.x.so=bin;p/s/__init__.py;p/s/c.py | s | 1 | p/app.py | withheld | withheld
p/__init__.py;p/__init__/.x.so=bin;p/child.py | p.child | 0 | app.py | withheld | withheld
__init__.so=bin;p/__init__.py;p/child.py | p.child | 0 | app.py | source:p/child.py | source:p/child.py
__init__.so=bin;p/__init__.py;p/child.py |  | 1 | app.py | withheld | withheld
__init__.so=bin;p/__init__.py;p/child.py | p | 1 | app.py | withheld | source:p/__init__.py
.so=bin;p/__init__.py;p/child.py | p.child | 0 | app.py | source:p/child.py | source:p/child.py
.so=bin;p/__init__.py;p/child.py |  | 1 | app.py | withheld | withheld
.so=bin;p/__init__.py;p/child.py | p | 1 | app.py | withheld | source:p/__init__.py
m.py;p/__init__.py;p/c.py | m | 0 | app.py | source:m.py | source:m.py
p/__init__.py;p/c.py | p/c | 0 | app.py | withheld | source:p/c.py
p/__init__.py;p/c.py | p.c | 0 | app.py | source:p/c.py | source:p/c.py
p/__init__.py;p/c.py | c | 1 | p//z.py | withheld | absent
p/__init__.py;p/class.py | p.class | 0 | app.py | source:p/class.py | source:p/class.py
";

fn content(kind: &str) -> Vec<u8> {
    match kind {
        "rej" => b"from m import a,\n".to_vec(),
        "big" => vec![b'#'; 2 * 1024 * 1024 + 1],
        "latin" => b"x = '\xe9'\n".to_vec(),
        "bin" => b"\0".to_vec(),
        "text" | "unreadable" => b"x = 1\n".to_vec(),
        "gitfile" => b"gitdir: ../.git/modules/sub\n".to_vec(),
        text => text.replace("\\n", "\n").into_bytes(),
    }
}

/// Builds the row's tree; false when an `unreadable` file can still be read (a user that file
/// mode bits do not restrict), so the row cannot be reproduced.
#[cfg(unix)]
fn build(root: &Path, files: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;

    let mut faithful = true;
    let mut directory_links = Vec::new();
    for spec in files.split(';') {
        if let Some((path, target)) = spec.split_once("=>") {
            directory_links.push((path, target));
            continue;
        }
        let (path, link) = spec
            .split_once("->")
            .map_or((spec, None), |(p, t)| (p, Some(t)));
        let (path, kind) = path.split_once('=').unwrap_or((path, "text"));
        let full = root.join(path);
        if kind == "dir" {
            fs::create_dir_all(&full).unwrap();
            continue;
        }
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        match link {
            Some(target) => std::os::unix::fs::symlink(target, &full).unwrap(),
            None => fs::write(&full, content(kind)).unwrap(),
        }
        if kind == "unreadable" {
            fs::set_permissions(&full, fs::Permissions::from_mode(0o000)).unwrap();
            faithful &= fs::read(&full).is_err();
        }
    }
    for (path, target) in directory_links {
        let full = root.join(path);
        let real = full.parent().unwrap().join(target);
        if full.is_dir() {
            fs::rename(&full, &real).unwrap();
        } else {
            fs::create_dir_all(&real).unwrap();
            fs::write(real.join("__init__.py"), b"x = 1\n").unwrap();
        }
        std::os::unix::fs::symlink(target, &full).unwrap();
    }
    faithful
}

fn class(answer: &ModuleLookup) -> String {
    match answer {
        ModuleLookup::Source(path) => format!("source:{path}"),
        ModuleLookup::Namespace(_) => "namespace".into(),
        ModuleLookup::Absent => "absent".into(),
        ModuleLookup::Unavailable(_) => "withheld".into(),
    }
}

#[cfg(unix)]
#[test]
fn generated_resolution_rows_match_and_never_grant_a_source_the_script_refuses() {
    let mut failures = Vec::new();
    for row in ROWS.lines() {
        let fields: Vec<&str> = row.split(" | ").collect();
        let &[files, module, level, importing, port, script] = fields.as_slice() else {
            panic!("row {row:?}");
        };
        assert!(
            !port.starts_with("source:") || port == script,
            "looser row {row:?}"
        );
        let repo = tempfile::tempdir().unwrap();
        if !build(repo.path(), files) {
            continue;
        }
        let inventory = Inventory::load(repo.path()).unwrap();
        let level: usize = level.parse().unwrap();
        let answer = class(&inventory.resolve(module, level, importing));
        if answer != port {
            failures.push(format!(
                "{module:?} level {level} from {importing} in [{files}]: {answer}, expected {port}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} rows:\n{}",
        failures.len(),
        ROWS.lines().count(),
        failures.join("\n")
    );
}
