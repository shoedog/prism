use super::*;

#[test]
fn xread_s3b_w1_value_walk_checks_enclosed_write_paths() {
    let raw = "class T { void f() {
        Object carrier = new Object() {
            void run() {
                a[0]++;
                --a[1];
                a[2] += 1;
                a[3] = i;
                box.items[0][1]++;
                owner.super.items[0]++;
                int value = switch (i) { default: a[4]++; yield 0; };
                int binary = a[5]++ + 1;
                int masked = a[(a /*receiver*/ [6] = 1)];
                int same = a[7] > 0 ? a[8]++ : 0;
                int prefix = a[(++ /*operator*/ (a[9]))];
                int index = a[i++] + 1;
                int read = a[10];
                int differentArray = a[(b[0] = 1)];
            }
        };
    } }";
    let p = ParsedFile::parse("T.java", raw, Language::Java).unwrap();
    assert!(!p.tree.root_node().has_error());
    let outer = raw.find("carrier").unwrap();
    let decl = p
        .tree
        .root_node()
        .descendant_for_byte_range(outer, outer + "carrier".len())
        .unwrap()
        .parent()
        .unwrap();
    assert_eq!(decl.kind(), "variable_declarator");
    let mut failures = Vec::new();
    for (fragment, path, remove) in [
        ("a[0]++;", "a[]", false),
        ("--a[1];", "a[]", false),
        ("a[1]", "a[]", false),
        ("a[2] += 1;", "a[]", false),
        ("a[3] = i;", "a[]", false),
        ("a[3]", "a[]", false),
        ("box.items[0][1]++;", "box.items[]", false),
        ("box.items[0][1]++;", "box.other[]", true),
        ("owner.super.items[0]++;", "owner.super.items[]", false),
        ("a[4]++;", "a[]", false),
        ("a[5]++ + 1", "a[]", false),
        ("a[(a /*receiver*/ [6] = 1)]", "a[]", false),
        ("a[7] > 0 ? a[8]++ : 0", "a[]", false),
        ("a[(++ /*operator*/ (a[9]))]", "a[]", false),
        ("a[i++] + 1", "a[]", true),
        ("a[10]", "a[]", true),
        ("a[(b[0] = 1)]", "a[]", true),
    ] {
        let start = raw.find(fragment).unwrap();
        let span = PathSpan {
            path: AccessPath::from_expr(path),
            line: raw[..start].lines().count(),
            start_byte: start,
            end_byte: start + fragment.len(),
        };
        if obsolete(&p, decl, &span) != remove {
            failures.push(format!("{fragment} {path} expected remove={remove}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn xread_s3b_value_walk_preserves_independent_writes_only() {
    let raw = "class T { void f(Object src) {
        F task = () -> {
            for (Object each : src) { use(each); }
            try (R file = open()) { use(file); } catch (E ex) { use(ex); }
            int unset[];
            int bound = ++index;
            return switch (src) {
                case Box(/*inside*/ String nested) -> nested;
                case String plain -> plain;
                default -> src instanceof String pat && test(pat);
            };
        };
    } }";
    let p = ParsedFile::parse("T.java", raw, Language::Java).unwrap();
    assert!(!p.tree.root_node().has_error());
    let outer = raw.find("task").unwrap();
    let name = p
        .tree
        .root_node()
        .descendant_for_byte_range(outer, outer + 4)
        .unwrap();
    let decl = name.parent().unwrap();
    assert_eq!(decl.kind(), "variable_declarator");
    for (context, token, remove) in [
        ("Object each", "each", false),
        ("use(each)", "each", true),
        ("R file", "file", false),
        ("use(file)", "file", true),
        ("E ex", "ex", false),
        ("use(ex)", "ex", true),
        ("int unset[]", "unset[]", false),
        ("int bound", "bound", false),
        ("++index", "index", false),
        ("switch (src)", "src", true),
        ("String nested", "nested", false),
        ("-> nested", "nested", true),
        ("String plain", "plain", false),
        ("-> plain", "plain", true),
        ("String pat", "pat", false),
        ("test(pat)", "pat", true),
        ("/*inside*/", "/*inside*/", true),
        ("Object src", "src", false),
    ] {
        let start = raw.find(context).unwrap() + context.find(token).unwrap();
        let span = PathSpan {
            path: AccessPath::simple(token),
            line: raw[..start].lines().count(),
            start_byte: start,
            end_byte: start + token.len(),
        };
        assert_eq!(obsolete(&p, decl, &span), remove, "{context}");
    }
}

#[test]
fn xread_s3b_damaged_or_uncertain_spelling_keeps_carrier() {
    for raw in [
        "class T { void f(){ int a=read, bad=; } }",
        "class T { void f(){ // \\u000a /*\nint a = read;\n// */\n} }",
    ] {
        let p = ParsedFile::parse("T.java", raw, Language::Java).unwrap();
        let lines = (1..=raw.lines().count()).collect();
        let census = CMacroCensus::of_file(&p);
        for route in [AssignmentSpanRoute::Query, AssignmentSpanRoute::Manual] {
            let request = Request {
                file: &p,
                owner: p.tree.root_node(),
                lines: &lines,
                route,
                census: &census,
            };
            let (old, _) = legacy::collect(&request, DefSiteDispatch::Java, false);
            assert!(old.iter().any(|s| s.path.base == "read"));
            assert_eq!(collect(&request, true).0, old);
        }
    }
}
