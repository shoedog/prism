//! Frozen census expectations (lane 6 port, S1a). Every row and query answer in this file was
//! printed by the pilot script's own census (`_Mod`/`_HPModule` of the frozen oracle copy) for the
//! same fixture source, then frozen here; the Rust census must print the same rows.
use super::module::ModuleCensus;
use super::rows::{census_rows, PythonLines};
use crate::ast::ParsedFile;
use crate::languages::Language;

fn parse(source: &str) -> ParsedFile {
    ParsedFile::parse("fixture.py", source, Language::Python).unwrap()
}

fn census(source: &str) -> ModuleCensus {
    ModuleCensus::build(&parse(source)).expect("the fixture parses")
}

fn assert_rows(path: &str, source: &str, expected: &[&str]) {
    let (module, names) = census_rows(path, &parse(source));
    let mut actual = vec![serde_json::to_string(&module).unwrap()];
    actual.extend(names.iter().map(|row| serde_json::to_string(row).unwrap()));
    assert_eq!(actual, expected);
}

/// every import form: aliases, relative levels, `__future__`, repeated unaliased imports.
const IMPORTS: &str = "import os\nimport os.path\nimport a.b as c\nfrom m import x, y as z\nfrom . import q\nfrom ..p.r import s\nfrom __future__ import annotations\nimport a.b\n";

/// decorated, async and repeated definitions bind at `def`/`class`, bodies are not walked.
const DEFINITIONS: &str = "@dec\ndef f():\n    inner = 1\n\nasync def g():\n    pass\n\n@d1\n@d2(x)\nclass C(B):\n    attr = 2\n\nclass D: pass\nclass D: pass\n";

/// names a compound statement binds anywhere inside it, nested function bodies included.
const NESTED: &str = "if c:\n    a = 1\nelse:\n    a = 2\ntry:\n    import t1\n    from t2 import t3 as t4\nexcept E as err:\n    pass\nwith open(p) as (h1, *h2), q as h3:\n    pass\nfor i, (j, k) in z:\n    def nf(arg=1):\n        local = 1\n    class NC: pass\nwhile (w := 1):\n    pass\nm1 = m2 = src.attr\nann: int\nann2: T = v.w\naug += 1\n[l1, *l2] = x\n(par) = y.z\nlam = lambda q: (lw := q)\ncomp = [cv for cv in y]\n";

/// `global`, `nonlocal`, `del`, walrus, `type` aliases and module-level `match` captures.
const POISON: &str = "def f():\n    global g1\n    nonlocal_ = 1\n    del d1, (d2, d3)\n    (wal := 1)\n    match s:\n        case inner_cap: pass\n\ndef h():\n    def k():\n        nonlocal n1\n\ntype TA = int\ntype GA[U] = list[U]\nmatch v:\n    case [c1, *c2, *_] | Cls(c3, kw=c4) as c5: pass\n    case {'k': c6, **c7}: pass\n    case _: pass\n    case Color.RED: pass\ng1 = 1\n";

/// member writes: store and delete targets, setattr forms, table mutators.
const WRITES: &str = "a.b = 1\na.b.c = 2\nd[0] = 3\nd.e[1] = 4\nf[0].g = 5\n(h).i = 6\nj.__dict__['k'] = 7\nj2.__dict__x = 1\ndel l.m, n[0]\no.p += 1\nfor q.r, s in t: pass\n[1 for u.v in w]\nwith x as y.z: pass\nsetattr(sa, 'name', 1)\nsetattr(sb, nm, 1)\nbuiltins.delattr(sc, 'n2')\nobject.__setattr__(sd, 'n3', 1)\nsetattr(*args)\nsetattr(se.f, r'raw', 1)\nse2.__setattr__('x', 1)\napp.routes.append(r)\nX.__dict__.update(y)\napp.view_functions.pop('k')\nm.model_fields.get('k')\nbp.url_value_preprocessor(fn)\n(a2, b2.c) = 1, 2\nf2(x for x in y)\nsetattr(sf, 'a' 'b', 1)\nsetattr(sg, f'x', 1)\n";

/// writes followed through an alias and an absolute import.
const SPELLINGS: &str = "import os.path as osp\nx = osp\nfrom pkg import thing\nfrom . import rel\nx.a = 1\nthing.a.b = 2\nrel.a = 3\nplain.a = 4\n";

/// a two-module import cycle terminates.
const CYCLE: &str = "from b import a\nfrom a import b\na.v = 1\n";

/// a self-named import terminates within the path belt.
const SELF_NAMED: &str = "from celery_app import celery_app\ncelery_app.conf.beat_schedule = 1\n";

/// full-width identifiers are NFKC-normalized like Python's tokenizer.
const FULL_WIDTH: &str = "from ｆａｓｔａｐｉ import ＡＰＩＲｏｕｔｅｒ\nｒ = ＡＰＩＲｏｕｔｅｒ()\n@ｒ.get('/x')\ndef ｈ(q: str):\n    return q\n";

/// a file with a parse error has no census.
const SYNTAX_ERROR: &str = "def f(:\n    pass\n";

/// a star import withholds every binding.
const STAR: &str = "from m import *\nx = 1\n";

/// an aliased re-import is no longer a single module import.
const MIXED_IMPORTS: &str = "import a\nimport a as a\nimport b.c\nimport b.d\n";

/// CRLF and a BOM: Python line and column, raw byte.
const CRLF_BOM: &str = "\u{feff}import os\r\nx = 1\r\ny = (2)\r\nz = 3\n";

/// UTF-8 byte columns.
const UNICODE_COLUMN: &str = "é = 1; x = 2\n";

/// line continuations inside `nonlocal` are not names.
const CONTINUATION: &str =
    "def f():\n    x = 1\n    def g():\n        nonlocal \\\n            x, \\\n            y\n";

/// an unparenthesized `except A, B:` is rejected by Python 3.13: no census.
const EXCEPT_COMMA: &str = "try:\n    pass\nexcept A, B:\n    pass\nx = 1\n";

/// a block without a statement is rejected by Python: no census.
const EMPTY_BLOCK: &str = "items = [1]\nfor item in items:\nprint(item)\n";

/// an indented module-level statement is rejected by Python: no census.
const UNEXPECTED_INDENT: &str = "message = 'hi'\n    print(message)\n";

/// writes through an unaliased module import are not followed further.
const MODULE_IMPORTS: &str = "import os\nos.a = 1\nimport a.b\na.x = 2\n";

/// bare and `except*` handlers, `with` without a target, module `global`, a tuple statement.
const EXCEPT_FORMS: &str = "try:\n    pass\nexcept E:\n    pass\ntry:\n    pass\nexcept* F as eg:\n    pass\ntry:\n    pass\nexcept* G:\n    pass\nwith lock:\n    pass\nglobal gx\n(w := 1), 2\n";

/// an attribute as an `except` name is rejected by Python: no census.
const EXCEPT_ATTRIBUTE: &str = "try:\n    pass\nexcept E as a.b:\n    pass\n";

/// calls that write nothing, f-string, bytes, raw, triple-quoted and concatenated names.
const CALL_FORMS: &str = "get()(x)\nsetattr(f(), 'x', 1)\nget().update(x)\nsetattr(s1, f'{x}', 1)\nsetattr(s2, '''tq''', 1)\nsetattr(s3, b'x', 1)\nsetattr(s4)\nsetattr(s5, r'a\\b', 1)\nfoo.__setattr__('x', 1)\nsetattr(s6, ('p' 'q'), 1)\nsetattr(s7, 'p' f'q', 1)\n";

/// one-line blocks, `;`, parenthesized except tuples and comment indentation are valid.
const VALID_LAYOUT: &str = "if c: pass\nx = 1; y = 2\nclass A:\n    def f(self):\n        try:\n            pass\n        except (A, B) as e:\n            pass\n    # comment\n  # odd comment\n    z = 3\n";

#[test]
fn census_imports_rows_equal_the_script() {
    let expected: &[&str] = &[
        r##"{"file":"imports.py","kind":"census_module","poison":[],"star":false,"syntax_error":false,"writes":[]}"##,
        r##"{"binding":136,"bindings":[{"asname":null,"assigned":null,"byte":136,"column":0,"import_name":"a.b","level":null,"line":8,"module":null,"statement":"import"}],"file":"imports.py","kind":"census_name","name":"a","single_def":null,"single_import":["mod",136]}"##,
        r##"{"binding":101,"bindings":[{"asname":null,"assigned":null,"byte":101,"column":0,"import_name":"annotations","level":0,"line":7,"module":"__future__","statement":"from"}],"file":"imports.py","kind":"census_name","name":"annotations","single_def":null,"single_import":["from",101]}"##,
        r##"{"binding":25,"bindings":[{"asname":"c","assigned":null,"byte":25,"column":0,"import_name":"a.b","level":null,"line":3,"module":null,"statement":"import"}],"file":"imports.py","kind":"census_name","name":"c","single_def":null,"single_import":["modalias",25]}"##,
        r##"{"binding":null,"bindings":[{"asname":null,"assigned":null,"byte":0,"column":0,"import_name":"os","level":null,"line":1,"module":null,"statement":"import"},{"asname":null,"assigned":null,"byte":10,"column":0,"import_name":"os.path","level":null,"line":2,"module":null,"statement":"import"}],"file":"imports.py","kind":"census_name","name":"os","single_def":null,"single_import":["mod",0]}"##,
        r##"{"binding":65,"bindings":[{"asname":null,"assigned":null,"byte":65,"column":0,"import_name":"q","level":1,"line":5,"module":null,"statement":"from"}],"file":"imports.py","kind":"census_name","name":"q","single_def":null,"single_import":["from",65]}"##,
        r##"{"binding":81,"bindings":[{"asname":null,"assigned":null,"byte":81,"column":0,"import_name":"s","level":2,"line":6,"module":"p.r","statement":"from"}],"file":"imports.py","kind":"census_name","name":"s","single_def":null,"single_import":["from",81]}"##,
        r##"{"binding":41,"bindings":[{"asname":null,"assigned":null,"byte":41,"column":0,"import_name":"x","level":0,"line":4,"module":"m","statement":"from"}],"file":"imports.py","kind":"census_name","name":"x","single_def":null,"single_import":["from",41]}"##,
        r##"{"binding":41,"bindings":[{"asname":"z","assigned":null,"byte":41,"column":0,"import_name":"y","level":0,"line":4,"module":"m","statement":"from"}],"file":"imports.py","kind":"census_name","name":"z","single_def":null,"single_import":["from",41]}"##,
    ];
    assert_rows("imports.py", IMPORTS, expected);
}

#[test]
fn census_definitions_rows_equal_the_script() {
    let expected: &[&str] = &[
        r##"{"file":"definitions.py","kind":"census_module","poison":[],"star":false,"syntax_error":false,"writes":[]}"##,
        r##"{"binding":65,"bindings":[{"asname":null,"assigned":null,"byte":65,"column":0,"import_name":null,"level":null,"line":10,"module":null,"statement":"class"}],"file":"definitions.py","kind":"census_name","name":"C","single_def":65,"single_import":null}"##,
        r##"{"binding":null,"bindings":[{"asname":null,"assigned":null,"byte":91,"column":0,"import_name":null,"level":null,"line":13,"module":null,"statement":"class"},{"asname":null,"assigned":null,"byte":105,"column":0,"import_name":null,"level":null,"line":14,"module":null,"statement":"class"}],"file":"definitions.py","kind":"census_name","name":"D","single_def":null,"single_import":null}"##,
        r##"{"binding":5,"bindings":[{"asname":null,"assigned":null,"byte":5,"column":0,"import_name":null,"level":null,"line":2,"module":null,"statement":"def"}],"file":"definitions.py","kind":"census_name","name":"f","single_def":null,"single_import":null}"##,
        r##"{"binding":29,"bindings":[{"asname":null,"assigned":null,"byte":29,"column":0,"import_name":null,"level":null,"line":5,"module":null,"statement":"def"}],"file":"definitions.py","kind":"census_name","name":"g","single_def":null,"single_import":null}"##,
    ];
    assert_rows("definitions.py", DEFINITIONS, expected);
}

#[test]
fn census_definitions_queries_equal_the_script() {
    let census = census(DEFINITIONS);
    assert_eq!(census.binding("f", Some(5)).map(|b| b.start_byte), None);
    assert_eq!(census.binding("f", Some(6)).map(|b| b.start_byte), Some(5));
    assert_eq!(
        census.binding("C", Some(200)).map(|b| b.start_byte),
        Some(65)
    );
    assert_eq!(census.binding("D", Some(200)).map(|b| b.start_byte), None);
}

#[test]
fn census_nested_rows_equal_the_script() {
    let expected: &[&str] = &[
        r##"{"file":"nested.py","kind":"census_module","poison":["lw","w"],"star":false,"syntax_error":false,"writes":[]}"##,
        r##"{"binding":150,"bindings":[{"asname":null,"assigned":null,"byte":150,"column":0,"import_name":null,"level":null,"line":12,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"NC","single_def":null,"single_import":null}"##,
        r##"{"binding":null,"bindings":[{"asname":null,"assigned":null,"byte":0,"column":0,"import_name":null,"level":null,"line":1,"module":null,"statement":"other"},{"asname":null,"assigned":null,"byte":0,"column":0,"import_name":null,"level":null,"line":1,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"a","single_def":null,"single_import":null}"##,
        r##"{"binding":270,"bindings":[{"asname":null,"assigned":null,"byte":270,"column":0,"import_name":null,"level":null,"line":19,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"ann","single_def":null,"single_import":null}"##,
        r##"{"binding":279,"bindings":[{"asname":null,"assigned":"v.w","byte":279,"column":0,"import_name":null,"level":null,"line":20,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"ann2","single_def":null,"single_import":null}"##,
        r##"{"binding":293,"bindings":[{"asname":null,"assigned":null,"byte":293,"column":0,"import_name":null,"level":null,"line":21,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"aug","single_def":null,"single_import":null}"##,
        r##"{"binding":354,"bindings":[{"asname":null,"assigned":null,"byte":354,"column":0,"import_name":null,"level":null,"line":25,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"comp","single_def":null,"single_import":null}"##,
        r##"{"binding":32,"bindings":[{"asname":null,"assigned":null,"byte":32,"column":0,"import_name":null,"level":null,"line":5,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"err","single_def":null,"single_import":null}"##,
        r##"{"binding":105,"bindings":[{"asname":null,"assigned":null,"byte":105,"column":0,"import_name":null,"level":null,"line":10,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"h1","single_def":null,"single_import":null}"##,
        r##"{"binding":105,"bindings":[{"asname":null,"assigned":null,"byte":105,"column":0,"import_name":null,"level":null,"line":10,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"h2","single_def":null,"single_import":null}"##,
        r##"{"binding":105,"bindings":[{"asname":null,"assigned":null,"byte":105,"column":0,"import_name":null,"level":null,"line":10,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"h3","single_def":null,"single_import":null}"##,
        r##"{"binding":150,"bindings":[{"asname":null,"assigned":null,"byte":150,"column":0,"import_name":null,"level":null,"line":12,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"i","single_def":null,"single_import":null}"##,
        r##"{"binding":150,"bindings":[{"asname":null,"assigned":null,"byte":150,"column":0,"import_name":null,"level":null,"line":12,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"j","single_def":null,"single_import":null}"##,
        r##"{"binding":150,"bindings":[{"asname":null,"assigned":null,"byte":150,"column":0,"import_name":null,"level":null,"line":12,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"k","single_def":null,"single_import":null}"##,
        r##"{"binding":302,"bindings":[{"asname":null,"assigned":null,"byte":302,"column":0,"import_name":null,"level":null,"line":22,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"l1","single_def":null,"single_import":null}"##,
        r##"{"binding":302,"bindings":[{"asname":null,"assigned":null,"byte":302,"column":0,"import_name":null,"level":null,"line":22,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"l2","single_def":null,"single_import":null}"##,
        r##"{"binding":328,"bindings":[{"asname":null,"assigned":null,"byte":328,"column":0,"import_name":null,"level":null,"line":24,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"lam","single_def":null,"single_import":null}"##,
        r##"{"binding":150,"bindings":[{"asname":null,"assigned":null,"byte":150,"column":0,"import_name":null,"level":null,"line":12,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"local","single_def":null,"single_import":null}"##,
        r##"{"binding":null,"bindings":[{"asname":null,"assigned":null,"byte":328,"column":0,"import_name":null,"level":null,"line":24,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"lw","single_def":null,"single_import":null}"##,
        r##"{"binding":251,"bindings":[{"asname":null,"assigned":null,"byte":251,"column":0,"import_name":null,"level":null,"line":18,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"m1","single_def":null,"single_import":null}"##,
        r##"{"binding":251,"bindings":[{"asname":null,"assigned":null,"byte":251,"column":0,"import_name":null,"level":null,"line":18,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"m2","single_def":null,"single_import":null}"##,
        r##"{"binding":150,"bindings":[{"asname":null,"assigned":null,"byte":150,"column":0,"import_name":null,"level":null,"line":12,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"nf","single_def":null,"single_import":null}"##,
        r##"{"binding":316,"bindings":[{"asname":null,"assigned":"y.z","byte":316,"column":0,"import_name":null,"level":null,"line":23,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"par","single_def":null,"single_import":null}"##,
        r##"{"binding":32,"bindings":[{"asname":null,"assigned":null,"byte":32,"column":0,"import_name":null,"level":null,"line":5,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"t1","single_def":null,"single_import":null}"##,
        r##"{"binding":32,"bindings":[{"asname":null,"assigned":null,"byte":32,"column":0,"import_name":null,"level":null,"line":5,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"t4","single_def":null,"single_import":null}"##,
        r##"{"binding":null,"bindings":[{"asname":null,"assigned":null,"byte":226,"column":0,"import_name":null,"level":null,"line":16,"module":null,"statement":"other"}],"file":"nested.py","kind":"census_name","name":"w","single_def":null,"single_import":null}"##,
    ];
    assert_rows("nested.py", NESTED, expected);
}

#[test]
fn census_nested_queries_equal_the_script() {
    let census = census(NESTED);
    assert_eq!(
        census.binding("m1", Some(1000)).map(|b| b.start_byte),
        Some(251)
    );
    assert_eq!(
        census.binding("par", Some(1000)).map(|b| b.start_byte),
        Some(316)
    );
    assert_eq!(
        census.binding("lam", Some(1000)).map(|b| b.start_byte),
        Some(328)
    );
}

#[test]
fn census_poison_rows_equal_the_script() {
    let expected: &[&str] = &[
        r##"{"file":"poison.py","kind":"census_module","poison":["GA","TA","c1","c2","c3","c4","c5","c6","c7","d1","d2","d3","g1","n1","wal"],"star":false,"syntax_error":false,"writes":[]}"##,
        r##"{"binding":null,"bindings":[],"file":"poison.py","kind":"census_name","name":"GA","single_def":null,"single_import":null}"##,
        r##"{"binding":null,"bindings":[],"file":"poison.py","kind":"census_name","name":"TA","single_def":null,"single_import":null}"##,
        r##"{"binding":null,"bindings":[],"file":"poison.py","kind":"census_name","name":"c1","single_def":null,"single_import":null}"##,
        r##"{"binding":null,"bindings":[],"file":"poison.py","kind":"census_name","name":"c2","single_def":null,"single_import":null}"##,
        r##"{"binding":null,"bindings":[],"file":"poison.py","kind":"census_name","name":"c3","single_def":null,"single_import":null}"##,
        r##"{"binding":null,"bindings":[],"file":"poison.py","kind":"census_name","name":"c4","single_def":null,"single_import":null}"##,
        r##"{"binding":null,"bindings":[],"file":"poison.py","kind":"census_name","name":"c5","single_def":null,"single_import":null}"##,
        r##"{"binding":null,"bindings":[],"file":"poison.py","kind":"census_name","name":"c6","single_def":null,"single_import":null}"##,
        r##"{"binding":null,"bindings":[],"file":"poison.py","kind":"census_name","name":"c7","single_def":null,"single_import":null}"##,
        r##"{"binding":null,"bindings":[],"file":"poison.py","kind":"census_name","name":"d1","single_def":null,"single_import":null}"##,
        r##"{"binding":null,"bindings":[],"file":"poison.py","kind":"census_name","name":"d2","single_def":null,"single_import":null}"##,
        r##"{"binding":null,"bindings":[],"file":"poison.py","kind":"census_name","name":"d3","single_def":null,"single_import":null}"##,
        r##"{"binding":0,"bindings":[{"asname":null,"assigned":null,"byte":0,"column":0,"import_name":null,"level":null,"line":1,"module":null,"statement":"def"}],"file":"poison.py","kind":"census_name","name":"f","single_def":null,"single_import":null}"##,
        r##"{"binding":null,"bindings":[{"asname":null,"assigned":null,"byte":332,"column":0,"import_name":null,"level":null,"line":20,"module":null,"statement":"other"}],"file":"poison.py","kind":"census_name","name":"g1","single_def":null,"single_import":null}"##,
        r##"{"binding":120,"bindings":[{"asname":null,"assigned":null,"byte":120,"column":0,"import_name":null,"level":null,"line":9,"module":null,"statement":"def"}],"file":"poison.py","kind":"census_name","name":"h","single_def":null,"single_import":null}"##,
        r##"{"binding":null,"bindings":[],"file":"poison.py","kind":"census_name","name":"n1","single_def":null,"single_import":null}"##,
        r##"{"binding":null,"bindings":[],"file":"poison.py","kind":"census_name","name":"wal","single_def":null,"single_import":null}"##,
    ];
    assert_rows("poison.py", POISON, expected);
}

#[test]
fn census_writes_rows_equal_the_script() {
    let expected: &[&str] = &[
        r##"{"file":"writes.py","kind":"census_module","poison":[],"star":false,"syntax_error":false,"writes":["X","a.b","a.b.c","app.routes","app.view_functions","b2.c","bp","d","d.e","h.i","j","j2","l.m","n","o.p","object","q.r","sa.name","sb","sc.n2","sd.n3","se.f.raw","se2","sf.ab","sg","u.v","y.z"]}"##,
        r##"{"binding":467,"bindings":[{"asname":null,"assigned":null,"byte":467,"column":0,"import_name":null,"level":null,"line":26,"module":null,"statement":"other"}],"file":"writes.py","kind":"census_name","name":"a2","single_def":null,"single_import":null}"##,
        r##"{"binding":119,"bindings":[{"asname":null,"assigned":null,"byte":119,"column":0,"import_name":null,"level":null,"line":11,"module":null,"statement":"other"}],"file":"writes.py","kind":"census_name","name":"s","single_def":null,"single_import":null}"##,
    ];
    assert_rows("writes.py", WRITES, expected);
}

#[test]
fn census_writes_queries_equal_the_script() {
    let census = census(WRITES);
    assert!(census.changed("a", None, true));
    assert!(!census.changed("a", None, false));
    assert!(census.changed("a.b.c.d", None, false));
    assert!(census.changed("zz", Some("a.b"), false));
    assert!(census.changed("j", None, false));
    assert!(!census.changed("f", None, true));
    assert!(census.changed("sb", None, false));
    assert!(!census.changed("sa.other", None, false));
}

#[test]
fn census_spellings_rows_equal_the_script() {
    let expected: &[&str] = &[
        r##"{"file":"spellings.py","kind":"census_module","poison":[],"star":false,"syntax_error":false,"writes":["os.path.a","osp.a","pkg.thing.a.b","plain.a","rel.a","thing.a.b","x.a"]}"##,
        r##"{"binding":0,"bindings":[{"asname":"osp","assigned":null,"byte":0,"column":0,"import_name":"os.path","level":null,"line":1,"module":null,"statement":"import"}],"file":"spellings.py","kind":"census_name","name":"osp","single_def":null,"single_import":["modalias",0]}"##,
        r##"{"binding":52,"bindings":[{"asname":null,"assigned":null,"byte":52,"column":0,"import_name":"rel","level":1,"line":4,"module":null,"statement":"from"}],"file":"spellings.py","kind":"census_name","name":"rel","single_def":null,"single_import":["from",52]}"##,
        r##"{"binding":30,"bindings":[{"asname":null,"assigned":null,"byte":30,"column":0,"import_name":"thing","level":0,"line":3,"module":"pkg","statement":"from"}],"file":"spellings.py","kind":"census_name","name":"thing","single_def":null,"single_import":["from",30]}"##,
        r##"{"binding":22,"bindings":[{"asname":null,"assigned":"osp","byte":22,"column":0,"import_name":null,"level":null,"line":2,"module":null,"statement":"other"}],"file":"spellings.py","kind":"census_name","name":"x","single_def":null,"single_import":null}"##,
    ];
    assert_rows("spellings.py", SPELLINGS, expected);
}

#[test]
fn census_spellings_queries_equal_the_script() {
    let census = census(SPELLINGS);
    assert_eq!(census.spellings("x.a"), ["x.a", "osp.a", "os.path.a"]);
    assert_eq!(
        census.spellings("thing.a.b"),
        ["thing.a.b", "pkg.thing.a.b"]
    );
    assert_eq!(census.spellings("rel.a"), ["rel.a"]);
    assert_eq!(census.spellings("plain.a"), ["plain.a"]);
}

#[test]
fn census_cycle_rows_equal_the_script() {
    let expected: &[&str] = &[
        r##"{"file":"cycle.py","kind":"census_module","poison":[],"star":false,"syntax_error":false,"writes":["a.b.a.v","a.v","b.a.v"]}"##,
        r##"{"binding":0,"bindings":[{"asname":null,"assigned":null,"byte":0,"column":0,"import_name":"a","level":0,"line":1,"module":"b","statement":"from"}],"file":"cycle.py","kind":"census_name","name":"a","single_def":null,"single_import":["from",0]}"##,
        r##"{"binding":16,"bindings":[{"asname":null,"assigned":null,"byte":16,"column":0,"import_name":"b","level":0,"line":2,"module":"a","statement":"from"}],"file":"cycle.py","kind":"census_name","name":"b","single_def":null,"single_import":["from",16]}"##,
    ];
    assert_rows("cycle.py", CYCLE, expected);
}

#[test]
fn census_cycle_queries_equal_the_script() {
    let census = census(CYCLE);
    assert_eq!(census.spellings("a.v"), ["a.v", "b.a.v", "a.b.a.v"]);
}

#[test]
fn census_self_named_rows_equal_the_script() {
    let expected: &[&str] = &[
        r##"{"file":"self_named.py","kind":"census_module","poison":[],"star":false,"syntax_error":false,"writes":["celery_app.celery_app.conf.beat_schedule","celery_app.conf.beat_schedule"]}"##,
        r##"{"binding":0,"bindings":[{"asname":null,"assigned":null,"byte":0,"column":0,"import_name":"celery_app","level":0,"line":1,"module":"celery_app","statement":"from"}],"file":"self_named.py","kind":"census_name","name":"celery_app","single_def":null,"single_import":["from",0]}"##,
    ];
    assert_rows("self_named.py", SELF_NAMED, expected);
}

#[test]
fn census_self_named_queries_equal_the_script() {
    let census = census(SELF_NAMED);
    assert_eq!(
        census.spellings("celery_app.conf"),
        ["celery_app.conf", "celery_app.celery_app.conf"]
    );
}

#[test]
fn census_full_width_rows_equal_the_script() {
    let expected: &[&str] = &[
        r##"{"file":"full_width.py","kind":"census_module","poison":[],"star":false,"syntax_error":false,"writes":[]}"##,
        r##"{"binding":0,"bindings":[{"asname":null,"assigned":null,"byte":0,"column":0,"import_name":"APIRouter","level":0,"line":1,"module":"fastapi","statement":"from"}],"file":"full_width.py","kind":"census_name","name":"APIRouter","single_def":null,"single_import":["from",0]}"##,
        r##"{"binding":113,"bindings":[{"asname":null,"assigned":null,"byte":113,"column":0,"import_name":null,"level":null,"line":4,"module":null,"statement":"def"}],"file":"full_width.py","kind":"census_name","name":"h","single_def":null,"single_import":null}"##,
        r##"{"binding":62,"bindings":[{"asname":null,"assigned":null,"byte":62,"column":0,"import_name":null,"level":null,"line":2,"module":null,"statement":"other"}],"file":"full_width.py","kind":"census_name","name":"r","single_def":null,"single_import":null}"##,
    ];
    assert_rows("full_width.py", FULL_WIDTH, expected);
}

#[test]
fn census_syntax_error_rows_equal_the_script() {
    let expected: &[&str] = &[
        r##"{"file":"syntax_error.py","kind":"census_module","poison":[],"star":false,"syntax_error":true,"writes":[]}"##,
    ];
    assert_rows("syntax_error.py", SYNTAX_ERROR, expected);
}

#[test]
fn census_star_rows_equal_the_script() {
    let expected: &[&str] = &[
        r##"{"file":"star.py","kind":"census_module","poison":[],"star":true,"syntax_error":false,"writes":[]}"##,
        r##"{"binding":null,"bindings":[{"asname":null,"assigned":null,"byte":0,"column":0,"import_name":"*","level":0,"line":1,"module":"m","statement":"from"}],"file":"star.py","kind":"census_name","name":"*","single_def":null,"single_import":null}"##,
        r##"{"binding":null,"bindings":[{"asname":null,"assigned":null,"byte":16,"column":0,"import_name":null,"level":null,"line":2,"module":null,"statement":"other"}],"file":"star.py","kind":"census_name","name":"x","single_def":null,"single_import":null}"##,
    ];
    assert_rows("star.py", STAR, expected);
}

#[test]
fn census_mixed_imports_rows_equal_the_script() {
    let expected: &[&str] = &[
        r##"{"file":"mixed_imports.py","kind":"census_module","poison":[],"star":false,"syntax_error":false,"writes":[]}"##,
        r##"{"binding":null,"bindings":[{"asname":null,"assigned":null,"byte":0,"column":0,"import_name":"a","level":null,"line":1,"module":null,"statement":"import"},{"asname":"a","assigned":null,"byte":9,"column":0,"import_name":"a","level":null,"line":2,"module":null,"statement":"import"}],"file":"mixed_imports.py","kind":"census_name","name":"a","single_def":null,"single_import":null}"##,
        r##"{"binding":null,"bindings":[{"asname":null,"assigned":null,"byte":23,"column":0,"import_name":"b.c","level":null,"line":3,"module":null,"statement":"import"},{"asname":null,"assigned":null,"byte":34,"column":0,"import_name":"b.d","level":null,"line":4,"module":null,"statement":"import"}],"file":"mixed_imports.py","kind":"census_name","name":"b","single_def":null,"single_import":["mod",23]}"##,
    ];
    assert_rows("mixed_imports.py", MIXED_IMPORTS, expected);
}

#[test]
fn census_crlf_bom_rows_equal_the_script() {
    let expected: &[&str] = &[
        r##"{"file":"crlf_bom.py","kind":"census_module","poison":[],"star":false,"syntax_error":false,"writes":[]}"##,
        r##"{"binding":3,"bindings":[{"asname":null,"assigned":null,"byte":3,"column":0,"import_name":"os","level":null,"line":1,"module":null,"statement":"import"}],"file":"crlf_bom.py","kind":"census_name","name":"os","single_def":null,"single_import":["mod",3]}"##,
        r##"{"binding":14,"bindings":[{"asname":null,"assigned":null,"byte":14,"column":0,"import_name":null,"level":null,"line":2,"module":null,"statement":"other"}],"file":"crlf_bom.py","kind":"census_name","name":"x","single_def":null,"single_import":null}"##,
        r##"{"binding":21,"bindings":[{"asname":null,"assigned":null,"byte":21,"column":0,"import_name":null,"level":null,"line":3,"module":null,"statement":"other"}],"file":"crlf_bom.py","kind":"census_name","name":"y","single_def":null,"single_import":null}"##,
        r##"{"binding":30,"bindings":[{"asname":null,"assigned":null,"byte":30,"column":0,"import_name":null,"level":null,"line":4,"module":null,"statement":"other"}],"file":"crlf_bom.py","kind":"census_name","name":"z","single_def":null,"single_import":null}"##,
    ];
    assert_rows("crlf_bom.py", CRLF_BOM, expected);
}

#[test]
fn census_unicode_column_rows_equal_the_script() {
    let expected: &[&str] = &[
        r##"{"file":"unicode_column.py","kind":"census_module","poison":[],"star":false,"syntax_error":false,"writes":[]}"##,
        r##"{"binding":8,"bindings":[{"asname":null,"assigned":null,"byte":8,"column":8,"import_name":null,"level":null,"line":1,"module":null,"statement":"other"}],"file":"unicode_column.py","kind":"census_name","name":"x","single_def":null,"single_import":null}"##,
        r##"{"binding":0,"bindings":[{"asname":null,"assigned":null,"byte":0,"column":0,"import_name":null,"level":null,"line":1,"module":null,"statement":"other"}],"file":"unicode_column.py","kind":"census_name","name":"é","single_def":null,"single_import":null}"##,
    ];
    assert_rows("unicode_column.py", UNICODE_COLUMN, expected);
}

#[test]
fn census_continuation_rows_equal_the_script() {
    let expected: &[&str] = &[
        r##"{"file":"continuation.py","kind":"census_module","poison":["x","y"],"star":false,"syntax_error":false,"writes":[]}"##,
        r##"{"binding":0,"bindings":[{"asname":null,"assigned":null,"byte":0,"column":0,"import_name":null,"level":null,"line":1,"module":null,"statement":"def"}],"file":"continuation.py","kind":"census_name","name":"f","single_def":null,"single_import":null}"##,
        r##"{"binding":null,"bindings":[],"file":"continuation.py","kind":"census_name","name":"x","single_def":null,"single_import":null}"##,
        r##"{"binding":null,"bindings":[],"file":"continuation.py","kind":"census_name","name":"y","single_def":null,"single_import":null}"##,
    ];
    assert_rows("continuation.py", CONTINUATION, expected);
}

#[test]
fn census_except_comma_rows_equal_the_script() {
    let expected: &[&str] = &[
        r##"{"file":"except_comma.py","kind":"census_module","poison":[],"star":false,"syntax_error":true,"writes":[]}"##,
    ];
    assert_rows("except_comma.py", EXCEPT_COMMA, expected);
}

#[test]
fn census_empty_block_rows_equal_the_script() {
    let expected: &[&str] = &[
        r##"{"file":"empty_block.py","kind":"census_module","poison":[],"star":false,"syntax_error":true,"writes":[]}"##,
    ];
    assert_rows("empty_block.py", EMPTY_BLOCK, expected);
}

#[test]
fn census_unexpected_indent_rows_equal_the_script() {
    let expected: &[&str] = &[
        r##"{"file":"unexpected_indent.py","kind":"census_module","poison":[],"star":false,"syntax_error":true,"writes":[]}"##,
    ];
    assert_rows("unexpected_indent.py", UNEXPECTED_INDENT, expected);
}

#[test]
fn census_module_imports_rows_equal_the_script() {
    let expected: &[&str] = &[
        r##"{"file":"module_imports.py","kind":"census_module","poison":[],"star":false,"syntax_error":false,"writes":["a.x","os.a"]}"##,
        r##"{"binding":19,"bindings":[{"asname":null,"assigned":null,"byte":19,"column":0,"import_name":"a.b","level":null,"line":3,"module":null,"statement":"import"}],"file":"module_imports.py","kind":"census_name","name":"a","single_def":null,"single_import":["mod",19]}"##,
        r##"{"binding":0,"bindings":[{"asname":null,"assigned":null,"byte":0,"column":0,"import_name":"os","level":null,"line":1,"module":null,"statement":"import"}],"file":"module_imports.py","kind":"census_name","name":"os","single_def":null,"single_import":["mod",0]}"##,
    ];
    assert_rows("module_imports.py", MODULE_IMPORTS, expected);
}

#[test]
fn census_module_imports_queries_equal_the_script() {
    let census = census(MODULE_IMPORTS);
    assert_eq!(census.spellings("os.a"), ["os.a"]);
    assert_eq!(census.spellings("a.x"), ["a.x"]);
}

#[test]
fn census_except_forms_rows_equal_the_script() {
    let expected: &[&str] = &[
        r##"{"file":"except_forms.py","kind":"census_module","poison":["gx","w"],"star":false,"syntax_error":false,"writes":[]}"##,
        r##"{"binding":33,"bindings":[{"asname":null,"assigned":null,"byte":33,"column":0,"import_name":null,"level":null,"line":5,"module":null,"statement":"other"}],"file":"except_forms.py","kind":"census_name","name":"eg","single_def":null,"single_import":null}"##,
        r##"{"binding":null,"bindings":[{"asname":null,"assigned":null,"byte":127,"column":0,"import_name":null,"level":null,"line":15,"module":null,"statement":"other"}],"file":"except_forms.py","kind":"census_name","name":"gx","single_def":null,"single_import":null}"##,
        r##"{"binding":null,"bindings":[{"asname":null,"assigned":null,"byte":137,"column":0,"import_name":null,"level":null,"line":16,"module":null,"statement":"other"}],"file":"except_forms.py","kind":"census_name","name":"w","single_def":null,"single_import":null}"##,
    ];
    assert_rows("except_forms.py", EXCEPT_FORMS, expected);
}

#[test]
fn census_except_attribute_rows_equal_the_script() {
    let expected: &[&str] = &[
        r##"{"file":"except_attribute.py","kind":"census_module","poison":[],"star":false,"syntax_error":true,"writes":[]}"##,
    ];
    assert_rows("except_attribute.py", EXCEPT_ATTRIBUTE, expected);
}

#[test]
fn census_call_forms_rows_equal_the_script() {
    let expected: &[&str] = &[
        r##"{"file":"call_forms.py","kind":"census_module","poison":[],"star":false,"syntax_error":false,"writes":["foo","s1","s2.tq","s3","s5.a\\b","s6.pq","s7"]}"##,
    ];
    assert_rows("call_forms.py", CALL_FORMS, expected);
}

#[test]
fn census_call_forms_queries_equal_the_script() {
    let census = census(CALL_FORMS);
    assert!(!census.changed("s5", None, false));
    assert!(census.changed("s5.a\\b", None, false));
    assert!(census.changed("s1", None, false));
    assert!(census.changed("foo", None, false));
    assert!(!census.changed("get", None, true));
}

#[test]
fn census_valid_layout_rows_equal_the_script() {
    let expected: &[&str] = &[
        r##"{"file":"valid_layout.py","kind":"census_module","poison":[],"star":false,"syntax_error":false,"writes":[]}"##,
        r##"{"binding":24,"bindings":[{"asname":null,"assigned":null,"byte":24,"column":0,"import_name":null,"level":null,"line":3,"module":null,"statement":"class"}],"file":"valid_layout.py","kind":"census_name","name":"A","single_def":24,"single_import":null}"##,
        r##"{"binding":11,"bindings":[{"asname":null,"assigned":null,"byte":11,"column":0,"import_name":null,"level":null,"line":2,"module":null,"statement":"other"}],"file":"valid_layout.py","kind":"census_name","name":"x","single_def":null,"single_import":null}"##,
        r##"{"binding":18,"bindings":[{"asname":null,"assigned":null,"byte":18,"column":7,"import_name":null,"level":null,"line":2,"module":null,"statement":"other"}],"file":"valid_layout.py","kind":"census_name","name":"y","single_def":null,"single_import":null}"##,
    ];
    assert_rows("valid_layout.py", VALID_LAYOUT, expected);
}

#[test]
fn spellings_stay_within_the_path_belt() {
    let census = census("from celery_app import celery_app\n");
    let spellings = census.spellings("celery_app.conf");
    assert!(spellings.iter().all(|path| path.split('.').count() <= 17));
    let deep = (0..20)
        .map(|i| format!("p{i}"))
        .collect::<Vec<_>>()
        .join(".");
    assert!(
        census.spellings(&deep).is_empty(),
        "a path at the belt has no spelling"
    );
}

#[test]
fn binding_queries_refuse_poisoned_starred_and_repeated_names() {
    let module = census("x = 1\ny = 2\ny = 3\ndef f():\n    global x\n");
    assert!(module.binding("x", None).is_none(), "global poisons x");
    assert!(module.binding("y", None).is_none(), "two bindings");
    assert!(module.single_def("f").is_none(), "a def is not a class");
    let starred = census("from m import *\nclass C: pass\n");
    assert!(starred.binding("C", None).is_none());
    assert!(starred.single_def("C").is_none());
    assert!(starred.single_import("C").is_none());
}

#[test]
fn a_parse_error_or_missing_node_gives_no_census() {
    assert!(ModuleCensus::build(&parse("x = (1,\n")).is_none());
    assert!(ModuleCensus::build(&parse("x = 1\n")).is_some());
}

#[test]
fn python_lines_follow_the_tokenizer() {
    let lines = PythonLines::new("\u{feff}a\r\nb\rc\nd");
    assert_eq!(lines.position(3), (1, 0), "the BOM is not a column");
    assert_eq!(lines.position(6), (2, 0), "CRLF ends line 1");
    assert_eq!(lines.position(8), (3, 0), "a lone CR ends line 2");
    assert_eq!(lines.position(10), (4, 0));
}

#[test]
fn a_lone_carriage_return_is_a_parse_error_node_so_no_census() {
    // Declared deviation: Python ends a line at a lone CR, tree-sitter-python does not, so the
    // file parses with an ERROR node here and the port claims nothing in it.
    assert!(ModuleCensus::build(&parse("x = 1\ry = 2\n")).is_none());
    assert!(ModuleCensus::build(&parse("x = 1\r\ny = 2\n")).is_some());
}

#[test]
fn an_escaped_setattr_name_writes_the_receiver_itself() {
    // Declared deviation, stricter than the script: the script records `s.aA` for this name; the
    // census does not decode escape sequences, so it records a write of `s` itself.
    let module = census("setattr(s, 'a\\x41', 1)\nsetattr(t, r'a\\x41', 1)\n");
    assert_eq!(
        module.writes().iter().collect::<Vec<_>>(),
        ["s", "t.a\\x41"]
    );
    assert!(module.changed("s.other", None, false));
}
