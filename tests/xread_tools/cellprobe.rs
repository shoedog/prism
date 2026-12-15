// VENDORED from the #818 evidence repo (x-read-818/inventory/cells/tools/cellprobe.rs), unchanged, so the position rows' cell keys
// regenerate from this repository alone: `gen_positions.py --bins DIR` runs it in leaves mode (XINV_MODE=leaves). Cell key and
// counting rules: CELLS.md of the evidence repo; the key is lang|capture_root|parent.field|leaf_kind|eval|mask_state|text_class|co_walk.
// #818 X-READ layer-0 cell probe: ONE tool for fixtures, scenario snippets, matrix fixtures and corpora, so every cell key is
// produced by the same code. It re-implements the walk (src/ast/lvalues.rs:71-152, :601-650; roots assignments.rs:304-321) as a MODEL
// (ported from inventory/generator/dump/src/main.rs), classifies each leaf by (grammar position, MASK STATE, leaf-text class) and checks
// the model against the real extractor (ParsedFile::assignment_lvalue_spans_on_lines) per file and per leaf. Inventory only.
//
// Usage: cellprobe FILE...      env XINV_MODE=leaves (one JSON line per leaf) | agg (default: aggregated by cell key)
//                               env XINV_H_AS_CPP=1 parses .h as C++
use prism::access_path::AccessPath;
use prism::ast::ParsedFile;
use prism::languages::Language;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::{env, fs};
use tree_sitter::Node;

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}
fn trunc(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
fn is_plain(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '_') && s.chars().next().map_or(false, |c| c.is_alphabetic() || c == '_')
}
fn lv_cat(text: &str) -> (&'static str, Option<AccessPath>) {
    let l = text.trim();
    if l.starts_with('*') {
        let inner = l.trim_start_matches('*').trim();
        let inner = inner.trim_start_matches('(').trim_end_matches(')').trim();
        if !inner.is_empty() && is_plain(inner) {
            return ("STAR", Some(AccessPath::simple(inner)));
        }
        return ("EMPTY", None);
    }
    if l.contains("->") {
        let f = AccessPath::from_expr(l);
        return ("ARROW", Some(if f.fields.is_empty() { AccessPath::simple(f.base) } else { f }));
    }
    if l.contains('.') {
        let f = AccessPath::from_expr(l);
        return ("DOT", Some(if f.fields.is_empty() { AccessPath::simple(f.base) } else { f }));
    }
    if let Some(b) = l.find('[') {
        let base = l[..b].trim();
        if !base.is_empty() && is_plain(base) {
            return ("IDX", Some(AccessPath::from_expr(l)));
        }
        return ("EMPTY", None);
    }
    if !l.is_empty() && is_plain(l) {
        return ("PLAIN", Some(AccessPath::simple(l)));
    }
    ("EMPTY", None)
}

#[derive(Clone)]
struct Stop {
    rule: &'static str, // LEAF LEAF0 REC MEMBER TEXT
    cat: &'static str,  // lv_cat category for MEMBER/TEXT
    kind: String,       // node kind of the stop
    range: (usize, usize),
    path: Option<AccessPath>,
}
#[derive(Clone)]
struct Rec {
    root: String,
    parent: String,
    field: String,
    lk: String,
    ev: String,
    mask: String,
    tc: &'static str,
    geom: &'static str,
    pc: &'static str,
    sk: String,
    rule: String,
    infn: bool,
    pos: &'static str,
    line: usize,
    start: usize,
    end: usize,
    tok: String,
    idlike: bool,
    co: String,
}
struct Cx<'a> {
    src: &'a str,
    spans: Vec<(usize, usize, usize, String)>,
    recs: Vec<Rec>,
    root_tag: String,
    value_range: Option<(usize, usize)>,
    in_function: bool,
}
fn txt<'a>(cx: &Cx<'a>, n: Node) -> &'a str {
    &cx.src[n.start_byte()..n.end_byte()]
}
fn field_of(n: Node) -> String {
    if let Some(p) = n.parent() {
        let mut c = p.walk();
        for (i, ch) in p.children(&mut c).enumerate() {
            if ch.id() == n.id() {
                return p.field_name_for_child(i as u32).unwrap_or("-").to_string();
            }
        }
    }
    "-".into()
}
fn eval_ctx(leaf: Node, root_start: usize, root_end: usize) -> &'static str {
    let mut child = leaf;
    let mut cur = leaf.parent();
    while let Some(a) = cur {
        let k = a.kind();
        let fld = field_of(child);
        match k {
            "array_declarator" | "abstract_array_declarator" if fld == "size" => return "evaluated(vla-bound)",
            "sizeof_expression" | "alignof_expression" | "offsetof_expression" | "decltype" | "noexcept" | "requires_expression" => return "unevaluated",
            "argument_list" => {
                if let Some(p) = a.parent() {
                    if p.kind() == "generic_expression" {
                        let mut c = a.walk();
                        if a.named_children(&mut c).next().map(|x| x.id()) == Some(child.id()) {
                            return "unevaluated";
                        }
                    }
                }
            }
            _ => {}
        }
        if a.start_byte() <= root_start && a.end_byte() >= root_end {
            break;
        }
        child = a;
        cur = a.parent();
    }
    "evaluated"
}
fn leaf_kind_label(n: Node, text: &str) -> String {
    if n.is_named() {
        n.kind().to_string()
    } else if is_plain(text) {
        "anon-keyword".into()
    } else {
        "anon-punct".into()
    }
}
fn cls_path(leaf_text: &str, p: &Option<AccessPath>) -> &'static str {
    match p {
        Some(p) if p.fields.is_empty() && p.base == leaf_text => "DEF",
        Some(p) if p.base == leaf_text => "COVERED_BASE",
        Some(_) => "COVERED_OTHER",
        None => "NONE",
    }
}
fn tclass_of(text: &str, lk: &str) -> &'static str {
    if lk == "identifier" || lk == "field_identifier" {
        return if is_plain(text) { "plain" } else { "nonplain" };
    }
    match lv_cat(text).0 {
        "PLAIN" => "plain",
        "DOT" => "dot",
        "ARROW" => "arrow",
        "IDX" => "idx",
        "STAR" => "star",
        _ => "nonplain",
    }
}
// the canonical classification: mask state + leaf-text class + geometry of the span the walk emitted for this leaf
fn classify(lr: (usize, usize), ltext: &str, lk: &str, st: &Stop) -> (String, &'static str, &'static str, &'static str) {
    match st.rule {
        "LEAF" => ("unmasked".into(), "plain", "exact", "DEF"),
        "LEAF0" => ("unmasked".into(), "nonplain", "none", "NONE"),
        "REC" => ("unmasked".into(), tclass_of(ltext, lk), "none", "NONE"),
        "NOWALK" => ("no-walk".into(), "-", "none", "NONE"),
        _ => {
            let same = st.range == lr;
            let emitted = st.path.is_some();
            let geom = if !emitted { "none" } else if same { "exact" } else { "wide" };
            let pc = cls_path(ltext, &st.path);
            if same {
                ("unmasked".into(), tclass_of(ltext, lk), geom, pc)
            } else {
                let m = match (st.rule, st.cat) {
                    ("MEMBER", "EMPTY") => "member-empty",
                    ("MEMBER", _) => "member",
                    ("TEXT", "DOT") => "dot",
                    ("TEXT", "ARROW") => "arrow",
                    ("TEXT", "IDX") => "idx",
                    ("TEXT", "STAR") => "star",
                    _ => "plain-wide",
                };
                (format!("masked:{}", m), "-", geom, pc)
            }
        }
    }
}
fn record_leaves(cx: &mut Cx, n: Node, st: &Stop, rs: usize, re: usize) {
    if n.child_count() == 0 {
        let text = txt(cx, n).to_string();
        let interesting = n.is_named() || is_plain(&text) || text.contains('.') || text.contains("->");
        if !interesting {
            return;
        }
        let lk = leaf_kind_label(n, &text);
        if lk == "anon-punct" {
            return;
        }
        let (mask, tc, geom, pc) = classify((n.start_byte(), n.end_byte()), &text, &lk, st);
        let ev = if matches!(lk.as_str(), "primitive_type" | "type_identifier" | "anon-keyword" | "namespace_identifier" | "integral_type" | "boolean_type" | "floating_point_type" | "void_type") { "type-or-keyword-token".to_string() } else { eval_ctx(n, rs, re).to_string() };
        let idlike = lk.ends_with("identifier") || lk == "this";
        cx.recs.push(Rec {
            root: cx.root_tag.clone(),
            parent: n.parent().map(|p| p.kind().to_string()).unwrap_or_default(),
            field: field_of(n),
            lk,
            ev,
            mask,
            tc,
            geom,
            pc,
            sk: st.kind.clone(),
            rule: format!("{}{}", st.rule, if st.cat.is_empty() { String::new() } else { format!(":{}", st.cat) }),
            infn: cx.in_function,
            pos: match cx.value_range { Some((a, b)) if n.start_byte() >= a && n.end_byte() <= b => "value", Some(_) => "declarator", None => "target" },
            line: n.start_position().row + 1,
            start: n.start_byte(),
            end: n.end_byte(),
            tok: trunc(&text, 40),
            idlike,
            co: String::new(),
        });
        return;
    }
    let mut c = n.walk();
    let kids: Vec<Node> = n.children(&mut c).collect();
    for k in kids {
        record_leaves(cx, k, st, rs, re);
    }
}
fn walk(cx: &mut Cx, n: Node, rs: usize, re: usize) {
    let kind = n.kind();
    let line = n.start_position().row + 1;
    let rng = (n.start_byte(), n.end_byte());
    let is_member = matches!(kind, "field_expression" | "member_expression" | "selector_expression" | "attribute" | "field_access" | "dot_index_expression" | "method_index_expression" | "subscript_expression" | "index_expression" | "slice_expression");
    if is_member {
        let (cat, p) = lv_cat(txt(cx, n));
        if let Some(p) = &p {
            cx.spans.push((line, rng.0, rng.1, p.to_string()));
        }
        let st = Stop { rule: "MEMBER", cat, kind: kind.to_string(), range: rng, path: p };
        record_leaves(cx, n, &st, rs, re);
        return;
    }
    if matches!(kind, "identifier" | "shorthand_property_identifier_pattern" | "property_identifier" | "field_identifier") {
        let t = txt(cx, n);
        if is_plain(t) {
            cx.spans.push((line, rng.0, rng.1, AccessPath::simple(t).to_string()));
            let st = Stop { rule: "LEAF", cat: "", kind: kind.to_string(), range: rng, path: Some(AccessPath::simple(t)) };
            record_leaves(cx, n, &st, rs, re);
        } else {
            let st = Stop { rule: "LEAF0", cat: "", kind: kind.to_string(), range: rng, path: None };
            record_leaves(cx, n, &st, rs, re);
        }
        return;
    }
    if matches!(kind, "parenthesized_expression" | "rest_pattern" | "list_splat_pattern" | "dictionary_splat_pattern" | "spread_element" | "mutable_pattern" | "mut_pattern" | "reference_pattern" | "ref_pattern" | "tuple_pattern" | "pattern_list" | "expression_list" | "parenthesized_pattern") {
        let mut c = n.walk();
        let kids: Vec<Node> = n.children(&mut c).collect();
        for k in kids {
            walk(cx, k, rs, re);
        }
        return;
    }
    let (cat, p) = lv_cat(txt(cx, n));
    if let Some(p) = p {
        cx.spans.push((line, rng.0, rng.1, p.to_string()));
        let st = Stop { rule: "TEXT", cat, kind: kind.to_string(), range: rng, path: Some(p) };
        record_leaves(cx, n, &st, rs, re);
        return;
    }
    if n.child_count() == 0 {
        let st = Stop { rule: "REC", cat: "", kind: kind.to_string(), range: rng, path: None };
        record_leaves(cx, n, &st, rs, re);
        return;
    }
    let mut c = n.walk();
    let kids: Vec<Node> = n.children(&mut c).collect();
    for k in kids {
        walk(cx, k, rs, re);
    }
}
fn ancestors_in_function(n: Node) -> bool {
    let mut c = n.parent();
    while let Some(a) = c {
        if matches!(a.kind(), "function_definition" | "method_declaration" | "constructor_declaration" | "lambda_expression" | "static_initializer" | "initializer_block") {
            return true;
        }
        c = a.parent();
    }
    false
}

#[derive(Default)]
struct Agg {
    geom: [usize; 3], // exact wide none (model, per record)
    real: [usize; 3], // real extractor union at the leaf
    pc: BTreeMap<&'static str, usize>,
    sk: BTreeMap<String, usize>,
    rule: BTreeMap<String, usize>,
    infn: [usize; 2], // file-scope, in-function
    idlike: usize,
    multi_root: usize,
    fgeom: [usize; 3], // file-scope records by geometry
    perr: usize, // records from files with parse errors
    leaf_disagree: usize, // records whose leaf's model union != real union
    ex: [Vec<String>; 3],
    toks: BTreeMap<String, usize>,
}
fn fam(root: &str) -> &'static str {
    if root.starts_with("declaration.") || root.starts_with("local_variable_declaration.") || root.starts_with("field_declaration.") { "D1" }
    else if root.starts_with("init_declarator.") { "D2" }
    else if root.starts_with("assignment_expression.") { "A" }
    else if root.starts_with("update_expression.") { "U" }
    else { "?" }
}
fn gi(g: &str) -> usize {
    match g { "exact" => 0, "wide" => 1, _ => 2 }
}

fn main() {
    let mode_leaves = env::var("XINV_MODE").map(|v| v == "leaves").unwrap_or(false);
    let h_cpp = env::var("XINV_H_AS_CPP").map(|v| v == "1").unwrap_or(false);
    let mut cells: BTreeMap<String, Agg> = BTreeMap::new();
    let mut tot_files = 0usize;
    let mut bad_files = 0usize;
    for path in env::args().skip(1) {
        let src = match fs::read(&path) { Ok(b) => String::from_utf8_lossy(&b).into_owned(), Err(_) => continue };
        let ext = path.rsplit('.').next().unwrap_or("");
        let lang = match Language::from_extension(ext) { Some(l @ (Language::C | Language::Cpp | Language::Java)) => l, _ => continue };
        let lang = if h_cpp && ext == "h" { Language::Cpp } else { lang };
        let parsed = match ParsedFile::parse(&path, &src, lang) { Ok(p) => p, Err(_) => continue };
        let root = parsed.tree.root_node();
        let nlines = src.lines().count() + 2;
        let lines: BTreeSet<usize> = (1..=nlines).collect();
        let mut real: Vec<(usize, usize, usize, String)> = parsed.assignment_lvalue_spans_on_lines(&root, &lines).into_iter().map(|s| (s.line, s.start_byte, s.end_byte, s.path.to_string())).collect();
        real.sort();
        let is_java = lang == Language::Java;
        let lname = if is_java { "java" } else if lang == Language::Cpp { "cpp" } else { "c" };
        let mut cx = Cx { src: &src, spans: vec![], recs: vec![], root_tag: String::new(), value_range: None, in_function: false };
        let mut stack = vec![root];
        let mut caps: Vec<Node> = vec![];
        while let Some(n) = stack.pop() {
            let k = n.kind();
            let cap = if is_java { matches!(k, "assignment_expression" | "local_variable_declaration" | "field_declaration") } else { matches!(k, "assignment_expression" | "update_expression" | "declaration" | "init_declarator") };
            if cap { caps.push(n); }
            let mut c = n.walk();
            for ch in n.children(&mut c) { stack.push(ch); }
        }
        caps.sort_by_key(|n| (n.start_byte(), n.end_byte()));
        for n in &caps {
            let k = n.kind();
            cx.in_function = ancestors_in_function(*n);
            cx.value_range = None;
            let nostop = Stop { rule: "NOWALK", cat: "", kind: "-".into(), range: (0, 0), path: None };
            if matches!(k, "assignment_expression" | "update_expression") {
                cx.root_tag = format!("{}.left", k);
                match n.child_by_field_name("left") {
                    Some(l) => walk(&mut cx, l, l.start_byte(), l.end_byte()),
                    None => {
                        cx.root_tag = format!("{}(no root: field `left` absent)", k);
                        let arg = n.child_by_field_name("argument").unwrap_or(*n);
                        record_leaves(&mut cx, arg, &nostop, arg.start_byte(), arg.end_byte());
                    }
                }
                continue;
            }
            let name = n.child_by_field_name("pattern").or_else(|| n.child_by_field_name("name")).or_else(|| n.child_by_field_name("declarator"));
            cx.root_tag = format!("{}.declarator(first)", k);
            if let Some(d) = name {
                if d.kind() == "init_declarator" || d.kind() == "variable_declarator" {
                    if let Some(v) = d.child_by_field_name("value") { cx.value_range = Some((v.start_byte(), v.end_byte())); } else { cx.value_range = Some((d.end_byte(), d.end_byte())); }
                } else if k == "declaration" || k == "local_variable_declaration" || k == "field_declaration" {
                    if let Some(v) = n.child_by_field_name("value") { cx.value_range = Some((v.start_byte(), v.end_byte())); }
                }
                if k == "init_declarator" { cx.value_range = None; }
                walk(&mut cx, d, d.start_byte(), d.end_byte());
            } else {
                cx.root_tag = format!("{}(no declarator field: declaration_name fallback finds nothing)", k);
            }
        }
        // leaves no capture root walks: root NONE
        let mut seen: BTreeSet<(usize, usize)> = BTreeSet::new();
        for r in &cx.recs { seen.insert((r.start, r.end)); }
        let mut st2 = vec![root];
        while let Some(n) = st2.pop() {
            if n.child_count() == 0 {
                let t = &src[n.start_byte()..n.end_byte()];
                if n.is_named() && !seen.contains(&(n.start_byte(), n.end_byte())) && ancestors_in_function(n) && n.kind() != "comment" {
                    let lk = leaf_kind_label(n, t);
                    let idlike = lk.ends_with("identifier") || lk == "this";
                    cx.recs.push(Rec { root: "NONE(no capture root)".into(), parent: n.parent().map(|p| p.kind().to_string()).unwrap_or_default(), field: field_of(n), lk, ev: "evaluated".into(), mask: "no-walk".into(), tc: "-", geom: "none", pc: "NONE", sk: "-".into(), rule: "no-capture".into(), infn: true, pos: "-", line: n.start_position().row + 1, start: n.start_byte(), end: n.end_byte(), tok: trunc(t, 40), idlike, co: String::new() });
                }
                continue;
            }
            let mut c = n.walk();
            for ch in n.children(&mut c) { st2.push(ch); }
        }
        // co-walk determinant: the other (emitting) walks over the same leaf, as family:mask[:text-class]
        {
            let mut by_rng: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
            for (i, r) in cx.recs.iter().enumerate() { by_rng.entry((r.start, r.end)).or_default().push(i); }
            let toks: Vec<String> = cx.recs.iter().map(|r| if r.mask == "no-walk" { String::new() } else { format!("{}:{}{}", fam(&r.root), r.mask, if r.mask == "unmasked" { format!(":{}", r.tc) } else { String::new() }) }).collect();
            for (_, idx) in &by_rng {
                for &i in idx {
                    let mut o: Vec<&str> = idx.iter().filter(|&&j| j != i && !toks[j].is_empty()).map(|&j| toks[j].as_str()).collect();
                    o.sort(); o.dedup();
                    cx.recs[i].co = if o.is_empty() { "-".into() } else { o.join("+") };
                }
            }
        }
        // model vs real: span multiset
        let mut model = cx.spans.clone();
        model.sort();
        let model_ok = model == real;
        tot_files += 1;
        if !model_ok { bad_files += 1; }
        // real outcome per leaf range
        let exact_set: HashSet<(usize, usize)> = real.iter().map(|(_, s, e, _)| (*s, *e)).collect();
        let mut by_start: Vec<(usize, usize)> = real.iter().map(|(_, s, e, _)| (*s, *e)).collect();
        by_start.sort();
        let mut pref: Vec<usize> = Vec::with_capacity(by_start.len());
        let mut mx = 0usize;
        for (_, e) in &by_start { mx = mx.max(*e); pref.push(mx); }
        let real_of = |s: usize, e: usize| -> usize {
            if exact_set.contains(&(s, e)) { return 0; }
            let i = by_start.partition_point(|(a, _)| *a <= s);
            if i > 0 && pref[i - 1] >= e { 1 } else { 2 }
        };
        // leaf-level union of the model, by range
        let mut union: BTreeMap<(usize, usize), (usize, usize)> = BTreeMap::new(); // range -> (best geom idx, n records)
        for r in &cx.recs {
            let e = union.entry((r.start, r.end)).or_insert((3, 0));
            e.0 = e.0.min(gi(r.geom));
            e.1 += 1;
        }
        let lines_text: Vec<&str> = src.lines().collect();
        let line_text = |l: usize| trunc(lines_text.get(l - 1).map(|s| s.trim()).unwrap_or(""), 120);
        println!("{{\"rec\":\"file\",\"file\":{},\"lang\":\"{}\",\"model_ok\":{},\"parse_errors\":{},\"n_spans\":{},\"n_recs\":{}}}", esc(&path), lname, model_ok, parsed.parse_error_count, real.len(), cx.recs.len());
        for r in &cx.recs {
            let (ug, nrec) = union[&(r.start, r.end)];
            let ro = real_of(r.start, r.end);
            if mode_leaves {
                println!("{{\"rec\":\"leaf\",\"f\":{},\"lang\":\"{}\",\"l\":{},\"s\":{},\"e\":{},\"tok\":{},\"root\":{},\"parent\":{},\"field\":{},\"lk\":{},\"ev\":{},\"mask\":{},\"co\":{},\"tc\":\"{}\",\"geom\":\"{}\",\"pc\":\"{}\",\"real\":\"{}\",\"mu\":\"{}\",\"nrec\":{},\"sk\":{},\"rule\":{},\"infn\":{},\"pos\":\"{}\",\"idl\":{}}}",
                    esc(&path), lname, r.line, r.start, r.end, esc(&r.tok), esc(&r.root), esc(&r.parent), esc(&r.field), esc(&r.lk), esc(&r.ev), esc(&r.mask), esc(&r.co), r.tc, r.geom, r.pc,
                    ["exact", "wide", "none"][ro], ["exact", "wide", "none"][ug], nrec, esc(&r.sk), esc(&r.rule), r.infn, r.pos, r.idlike);
                continue;
            }
            let key = format!("{}|{}|{}.{}|{}|{}|{}|{}|{}", lname, r.root, r.parent, r.field, r.lk, r.ev, r.mask, r.tc, r.co);
            let a = cells.entry(key).or_default();
            if !r.infn { a.infn[0] += 1; a.fgeom[gi(r.geom)] += 1; continue; }  // file-scope leaves: counted only (no owner consumes them)
            let g = gi(r.geom);
            a.geom[g] += 1;
            a.real[ro] += 1;
            *a.pc.entry(r.pc).or_insert(0) += 1;
            *a.sk.entry(r.sk.clone()).or_insert(0) += 1;
            *a.rule.entry(r.rule.clone()).or_insert(0) += 1;
            a.infn[r.infn as usize] += 1;
            if r.idlike { a.idlike += 1; }
            if nrec > 1 { a.multi_root += 1; }
            if parsed.parse_error_count > 0 { a.perr += 1; }
            if ug != ro { a.leaf_disagree += 1; }
            if r.infn && a.ex[g].len() < 2 {
                a.ex[g].push(format!("{}:{}: {}", path, r.line, line_text(r.line)));
            }
            if a.toks.len() < 6 || a.toks.contains_key(&r.tok) { *a.toks.entry(r.tok.clone()).or_insert(0) += 1; }
        }
    }
    if !mode_leaves {
        let mj = |m: &BTreeMap<String, usize>| format!("{{{}}}", m.iter().map(|(k, v)| format!("{}:{}", esc(k), v)).collect::<Vec<_>>().join(","));
        for (k, a) in &cells {
            let pcs = format!("{{{}}}", a.pc.iter().map(|(k, v)| format!("\"{}\":{}", k, v)).collect::<Vec<_>>().join(","));
            let ex: Vec<String> = a.ex.iter().map(|v| format!("[{}]", v.iter().map(|x| esc(x)).collect::<Vec<_>>().join(","))).collect();
            println!("{{\"rec\":\"cell\",\"key\":{},\"geom\":[{},{},{}],\"real\":[{},{},{}],\"pc\":{},\"sk\":{},\"rule\":{},\"infn\":[{},{}],\"idl\":{},\"multi\":{},\"perr\":{},\"fgeom\":[{},{},{}],\"disagree\":{},\"ex\":{{\"exact\":{},\"wide\":{},\"none\":{}}},\"toks\":{}}}",
                esc(k), a.geom[0], a.geom[1], a.geom[2], a.real[0], a.real[1], a.real[2], pcs, mj(&a.sk), mj(&a.rule), a.infn[0], a.infn[1], a.idlike, a.multi_root, a.perr, a.fgeom[0], a.fgeom[1], a.fgeom[2], a.leaf_disagree, ex[0], ex[1], ex[2], mj(&a.toks));
        }
    }
    println!("{{\"rec\":\"summary\",\"files\":{},\"model_mismatch_files\":{}}}", tot_files, bad_files);
}
