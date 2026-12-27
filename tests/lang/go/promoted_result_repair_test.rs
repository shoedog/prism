use super::call_answers::{answer, vetted};
use super::promoted_result_test::{all, Is};
use super::test_support::load_graph;

const REMOTE: &str = "package remote
type Base struct{ Core }
type Core struct{}
type Result struct{}
func (Core) Ping() Result { return Result{} }
func (Core) M() {}
func (Result) Err() string { return \"\" }
";
const RIGHT: &str = "package right
type Result struct{}
type Core struct{}
func (Result) Err() string { return \"\" }
func (Core) M() {}
";

#[test]
fn promoted_result_repair_refuses_an_alias_to_an_outside_module() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("scanned");
    let write = |path: &str, source: &str| {
        let file = temp.path().join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, source).unwrap();
    };
    write(
        "scanned/go.mod",
        "module example\n\ngo 1.22\n\n\
        require dep.local/remote v0.0.0\nreplace dep.local/remote => ../remote\n",
    );
    write(
        "remote/go.mod",
        "module dep.local/remote\n\ngo 1.22\n\n\
        require example v0.0.0\nreplace example => ../scanned\n",
    );
    write(
        "remote/remote.go",
        "package remote
import \"example/right\"
type Base struct{ Core }
type Core struct{}
func (Core) Ping() right.Result { return right.Result{} }
func (Core) M() {}
",
    );
    write("scanned/decoy/remote/remote.go", REMOTE);
    write("scanned/right/right.go", RIGHT);
    let files = [
        (
            "copied.go",
            "package example
import \"dep.local/remote\"
type Client = remote.Base
type Holder struct{ Client Client }
type Server struct{ Holder }
func Copied(p Client) string { c := p; return c.Ping().Err() }
",
            "c.Ping().Err()",
            "Err",
        ),
        (
            "local.go",
            "package example
func Local(p Client) string { c := p; s := c.Ping(); return s.Err() }
",
            "s.Err()",
            "Err",
        ),
        (
            "field.go",
            "package example
func FromField(h Holder) string { c := h.Client; return c.Ping().Err() }
",
            "c.Ping().Err()",
            "Err",
        ),
        (
            "field_local.go",
            "package example
func FieldLocal(h Holder) { x := h.Client; x.M() }
",
            "x.M()",
            "M",
        ),
        (
            "embedded_field.go",
            "package example
func EmbeddedField(s Server) { s.Client.M() }
",
            "s.Client.M()",
            "M",
        ),
    ];
    for (file, source, _, _) in files {
        write(&format!("scanned/{file}"), source);
    }
    if std::env::var_os("PRISM_GO_VET").is_some() {
        let output = std::process::Command::new("go")
            .args(["vet", "./..."])
            .current_dir(&root)
            .env("GOPROXY", "off")
            .env("GOSUMDB", "off")
            .env("GOTOOLCHAIN", "local")
            .env("GOWORK", "off")
            .output()
            .expect("run offline go vet");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let graph = load_graph(&root);
    let misses: Vec<_> = files
        .iter()
        .filter_map(|&(file, source, call, method)| {
            let got = answer(&graph, source, file, call);
            let owner = if method == "Err" { "Result" } else { "Core" };
            // Whole answers with the field-local, promoted-field and promoted-result readers off.
            let targets = if matches!(file, "local.go" | "embedded_field.go") {
                vec!["drop ExternalReceiver".to_string()]
            } else {
                vec![
                    format!("{owner} decoy/remote/remote.go nameonly"),
                    format!("{owner} right/right.go nameonly"),
                ]
            };
            let want = (targets, Vec::new());
            (got != want).then(|| format!("{file} `{call}`: got {got:?}, want {want:?}"))
        })
        .collect();
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

#[test]
fn promoted_result_repair_keeps_aliases_proved_by_their_import_paths() {
    for (declaration, extra, decoy) in [
        (
            "import \"example/remote\"\ntype Client = remote.Base",
            "",
            false,
        ),
        (
            "import renamed \"example/remote\"\ntype Client = renamed.Base",
            "",
            false,
        ),
        (
            "import \"example/bridge\"\ntype Client = bridge.Base",
            "import renamed \"example/remote\"\ntype Base = renamed.Base",
            true,
        ),
        (
            "import \"example/remote\"\ntype Client = remote.Base",
            "",
            true,
        ),
    ] {
        let source = format!(
            "package example\n{declaration}\n\
            func Copied(p Client) string {{ c := p; return c.Ping().Err() }}\n"
        );
        let bridge = format!("package bridge\n{extra}\n");
        let mut files = vec![("main.go", source.as_str()), ("remote/remote.go", REMOTE)];
        if !extra.is_empty() {
            files.push(("bridge/bridge.go", &bridge));
        }
        if decoy {
            files.push(("decoy/remote/remote.go", REMOTE));
        }
        all(
            &vetted(&files, &[""]),
            &[(
                "main.go",
                "c.Ping().Err()",
                Is::Direct("Result remote/remote.go"),
            )],
        );
    }
}

#[test]
fn promoted_result_repair_ignores_constructor_declarations_in_unread_files() {
    let files = [
        (
            "use.go",
            "package example
type Actual struct{}
func (Actual) Err() string { return \"\" }
var NewClient = func() Actual { return Actual{} }
func Use() string { c := NewClient(); return c.Err() }
func Visible() string { r := NewReal(); return r.Err() }
",
        ),
        (
            "client.go",
            "package example
type Client struct{}
func (Client) Err() string { return \"\" }
type Real struct{}
func (Real) Err() string { return \"\" }
func NewReal() Real { return Real{} }
",
        ),
    ];
    let plain = vetted(&files, &[""]);
    plain.direct("use.go", "r.Err()", "Real client.go");
    let want = plain.ask("use.go", "c.Err()");
    let misses: Vec<_> = ["_old.go", ".old.go"]
        .iter()
        .filter_map(|&file| {
            let mut with_ignored = files.to_vec();
            with_ignored.push((
                file,
                "package example\nfunc NewClient() Actual { return Actual{} }\n",
            ));
            let got = vetted(&with_ignored, &[""]).ask("use.go", "c.Err()");
            (got != want).then(|| format!("{file}: got {got:?}, want {want:?}"))
        })
        .collect();
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

#[test]
fn promoted_result_repair_ignores_nearer_methods_in_unread_files() {
    let files = [
        ("remote/remote.go", REMOTE),
        (
            "use.go",
            "package example
import \"example/remote\"
type Client struct{ remote.Core }
func Use(c Client) string { return c.Ping().Err() }
",
        ),
    ];
    let plain = vetted(&files, &[""]);
    plain.direct("use.go", "c.Ping().Err()", "Result remote/remote.go");
    let misses: Vec<_> = ["_old.go", ".old.go"]
        .iter()
        .filter_map(|&file| {
            let mut with_ignored = files.to_vec();
            with_ignored.push((
                file,
                "package example
type Wrong struct{}
func (Client) Ping() Wrong { return Wrong{} }
func (Wrong) Err() string { return \"\" }
",
            ));
            let built = vetted(&with_ignored, &[""]);
            ["c.Ping()", "c.Ping().Err()"].into_iter().find_map(|call| {
                let got = built.ask("use.go", call);
                let want = plain.ask("use.go", call);
                (got != want).then(|| format!("{file} `{call}`: got {got:?}, want {want:?}"))
            })
        })
        .collect();
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

#[test]
fn promoted_result_repair_ignores_alternative_package_vars_in_unread_files() {
    let files = [
        ("remote/remote.go", REMOTE),
        (
            "use.go",
            "package example
import \"example/remote\"
type Client struct{ remote.Core }
var client Client
func Use() string { client.M(); return client.Ping().Err() }
",
        ),
    ];
    let plain = vetted(&files, &[""]);
    plain.direct("use.go", "client.M()", "Core remote/remote.go");
    plain.direct("use.go", "client.Ping().Err()", "Result remote/remote.go");
    for file in ["_old.go", ".old.go"] {
        let mut with_ignored = files.to_vec();
        with_ignored.push((file, "package example\nvar client string\n"));
        let built = vetted(&with_ignored, &[""]);
        for call in ["client.M()", "client.Ping().Err()"] {
            assert_eq!(
                built.ask("use.go", call),
                plain.ask("use.go", call),
                "{file}: {call}"
            );
        }
    }
}
