use super::*;
use crate::languages::Language::{Go, C};
use std::collections::BTreeMap;

fn build_go(files: &[(&str, &str)]) -> CallGraph {
    let mut map = BTreeMap::new();
    for (path, src) in files {
        map.insert(path.to_string(), ParsedFile::parse(path, src, Go).unwrap());
    }
    CallGraph::build(&map)
}

fn fid<'a>(cg: &'a CallGraph, name: &str) -> &'a FunctionId {
    cg.functions
        .get(name)
        .unwrap_or_else(|| panic!("no function named {name}"))
        .first()
        .unwrap()
}

#[test]
fn form_a_composite_literal_field_recorded_with_field_key() {
    let cg = build_go(&[(
        "main.go",
        "package main\n\
type Command struct {\n\tRun func()\n}\n\
func helper() {}\n\
func main() {\n\tc := Command{Run: helper}\n\t_ = c\n}\n",
    )]);
    let target = fid(&cg, "helper").clone();
    let enclosing = fid(&cg, "main").clone();
    let reg = cg
        .go_registrations
        .iter()
        .find(|r| r.target == target && r.enclosing == enclosing)
        .expect("form (a) registration recorded");
    assert!(reg.field_key.is_some(), "known struct+field -> field-keyed");
    assert_eq!(reg.field_key.as_ref().unwrap().1, "Run");
    assert_eq!(reg.site.line, 7); // `c := Command{Run: helper}` line
    assert_eq!(cg.go_registration_unknown_owner_recorded, 0);
}

#[test]
fn form_b_field_assignment_recorded_with_field_key() {
    let cg = build_go(&[(
        "main.go",
        "package main\n\
type Command struct {\n\tRun func()\n}\n\
func helper() {}\n\
func register() {\n\tvar cmd Command\n\tcmd.Run = helper\n}\n",
    )]);
    let target = fid(&cg, "helper").clone();
    let enclosing = fid(&cg, "register").clone();
    let reg = cg
        .go_registrations
        .iter()
        .find(|r| r.target == target && r.enclosing == enclosing)
        .expect("form (b) registration recorded");
    assert!(reg.field_key.is_some());
    assert_eq!(reg.field_key.as_ref().unwrap().1, "Run");
    assert_eq!(cg.go_registration_ambiguous_owner_skips, 0);
}

/// `helper` is handed to the field `Run`, for the reader of the row alone.
fn assert_recorded_without_key(cg: &CallGraph) {
    let records: Vec<_> = cg.go_registrations.iter().collect();
    let [record] = records[..] else {
        panic!("{records:?}")
    };
    assert_eq!(record.target, *fid(cg, "helper"));
    assert_eq!(record.field.as_deref(), Some("Run"));
    assert_eq!(record.field_key, None);
}

#[test]
fn form_b_unrecoverable_owner_type_has_no_field_key_and_is_counted() {
    // `cmd := getCommand()` — a short var decl whose RHS is a plain call
    // (not the `New*` constructor-name heuristic Go recovery uses), so
    // the owner type is NOT recoverable at all. The record has no key
    // that a call could read, and is counted.
    let cg = build_go(&[(
        "main.go",
        "package main\n\
type Command struct {\n\tRun func()\n}\n\
func helper() {}\n\
func getCommand() Command { return Command{} }\n\
func register() {\n\tcmd := getCommand()\n\tcmd.Run = helper\n}\n",
    )]);
    assert_recorded_without_key(&cg);
    assert_eq!(cg.go_registration_ambiguous_owner_skips, 1);
}

#[test]
fn form_b_multiple_bindings_before_assignment_is_ambiguous() {
    // Two `var cmd Command` bindings of the SAME name before the
    // assignment (tree-sitter doesn't enforce Go's real "no redeclare"
    // rule) forces `receiver_type_in_fn`'s existing shadow-bail
    // (`bindings > 1 -> None`) — the owner type is not UNIQUELY
    // recovered, so the record has no key and is counted.
    let cg = build_go(&[(
        "main.go",
        "package main\n\
type Command struct {\n\tRun func()\n}\n\
func helper() {}\n\
func register() {\n\tvar cmd Command\n\tvar cmd Command\n\tcmd.Run = helper\n}\n",
    )]);
    assert_recorded_without_key(&cg);
    assert_eq!(cg.go_registration_ambiguous_owner_skips, 1);
}

#[test]
fn form_c_call_argument_recorded_without_field_key() {
    let cg = build_go(&[(
        "main.go",
        "package main\n\
func helper() {}\n\
func Register(f func()) {}\n\
func main() {\n\tRegister(helper)\n}\n",
    )]);
    let target = fid(&cg, "helper").clone();
    let enclosing = fid(&cg, "main").clone();
    let reg = cg
        .go_registrations
        .iter()
        .find(|r| r.target == target && r.enclosing == enclosing)
        .expect("form (c) registration recorded");
    assert!(
        reg.field_key.is_none(),
        "form (c) never carries a field key"
    );
}

#[test]
fn shadowed_identifier_is_skipped_and_counted() {
    // `helper` is locally re-bound inside `main`, so the reference at the
    // call-argument site names the LOCAL, not the free function -> must
    // be skipped, not recorded.
    let cg = build_go(&[(
        "main.go",
        "package main\n\
func helper() {}\n\
func Register(f func()) {}\n\
func main() {\n\thelper := func() {}\n\t_ = helper\n\tRegister(helper)\n}\n",
    )]);
    let target = fid(&cg, "helper").clone();
    assert!(
        !cg.go_registrations.iter().any(|r| r.target == target),
        "shadowed identifier must not be recorded as a registration"
    );
    assert_eq!(cg.go_registration_shadowed_skips, 1);
}

#[test]
fn cross_package_bare_name_is_never_matched() {
    // `helper` exists only in package `other` (a different directory);
    // package `main`'s `Register(helper)` must NOT resolve cross-package
    // by bare name (spec-review MAJOR: never bare cross-package matching).
    // Since `helper` isn't in-repo from `main`'s package/file perspective,
    // no registration should be recorded at all (no false cross-package
    // hit, and no false-negative panic either).
    let cg = build_go(&[
        ("other/helper.go", "package other\nfunc helper() {}\n"),
        (
            "main/main.go",
            "package main\nfunc Register(f func()) {}\nfunc main() {\n\tRegister(helper)\n}\n",
        ),
    ]);
    assert!(
        cg.go_registrations.is_empty(),
        "cross-package bare name must never resolve into a registration"
    );
}

#[test]
fn non_go_files_leave_registration_state_empty() {
    let mut files = BTreeMap::new();
    files.insert(
            "main.c".to_string(),
            ParsedFile::parse(
                "main.c",
                "struct Command { void (*run)(); };\nvoid helper() {}\nvoid main() { struct Command c = { .run = helper }; }\n",
                C,
            )
            .unwrap(),
        );
    let cg = CallGraph::build(&files);
    assert!(cg.go_registrations.is_empty());
    assert_eq!(cg.go_registration_shadowed_skips, 0);
    assert_eq!(cg.go_registration_ambiguous_owner_skips, 0);
    assert_eq!(cg.go_registration_unknown_owner_recorded, 0);
}

/// A literal of a type that the repository does not declare: the function is handed on, and no
/// field key says that a call of `c.Run()` may run it.
#[test]
fn a_literal_of_an_unknown_type_is_recorded_without_a_field_key() {
    let cg = build_go(&[(
        "main.go",
        "package main\n\nimport \"example.com/ext\"\n\nfunc helper() {}\n\n\
         func build() any { return ext.Command{Run: helper} }\n",
    )]);
    let records: Vec<_> = cg.go_registrations.iter().collect();
    assert_eq!(records.len(), 1);
    assert_eq!(&records[0].target, fid(&cg, "helper"));
    assert_eq!(&records[0].enclosing, fid(&cg, "build"));
    assert_eq!(records[0].field_key, None);
    assert_eq!(cg.go_registration_unknown_owner_recorded, 1);
}

/// Without a known owner and field an assignment feeds no call.
#[test]
fn an_assignment_to_a_field_that_is_not_proved_has_no_field_key_and_is_counted() {
    for (package_level, declaration, assignment) in [
        // A type of another module.
        (
            "import \"example.com/ext\"",
            "c ext.Command",
            "c.Run = helper",
        ),
        // No field by that name.
        ("type T struct{ Hook any }", "c T", "c.Run = helper"),
        // The operand has no declaration in the function.
        (
            "var c = load()\n\nfunc load() any { return nil }",
            "",
            "c.Run = helper",
        ),
    ] {
        let source = format!(
            "package main\n\n{package_level}\n\nfunc helper() {{}}\n\n\
             func set({declaration}) {{ {assignment} }}\n"
        );
        let cg = build_go(&[("main.go", &source)]);
        assert_recorded_without_key(&cg);
        assert_eq!(cg.go_registration_ambiguous_owner_skips, 1, "{source}");
    }
}

/// The binding that a method value needs while its type is read is no fact of the graph.
#[test]
fn a_method_value_leaves_no_import_fact() {
    let cg = build_go(&[(
        "main.go",
        "package main\n\ntype T struct{ next *T }\n\nfunc (*T) serve() {}\n\nfunc use(...any) {}\n\n\
         func f(t *T) { use(t.serve, t.next.serve); t.serve(); t.next.serve() }\n",
    )]);
    assert_eq!(cg.go_registrations.len(), 2);
    assert!(cg.go_method_values.is_empty());
    let imports = &cg.go_import_facts.files["main.go"];
    assert_eq!((imports.sites.len(), imports.bases.len()), (1, 1));
}
