use super::CallGraph;

const USE: &str = "package p\n\nfunc setup(h *Host) []any {\n\treturn []any{h.conn.serve,\n\
    \t\tRoute{Run: h.face.serve}}\n}\n\nvar all = []any{host.conn.serve}\n";
const HOST: &str =
    "package p\n\ntype Host struct {\n\tconn *Conn\n\tface Server\n}\n\nvar host *Host\n\n\
    type Server interface{ serve() }\n\ntype Route struct{ Run func() }\n";
const CONN: &str = "package p\n\ntype Conn struct{}\n\nfunc (*Conn) serve() {}\n";
const OTHER: &str = "package p\n\ntype Other struct{}\n\nfunc (*Other) serve(int) {}\n";
pub(super) const FILES: [(&str, &str); 5] = [
    ("go.mod", "module example\n\ngo 1.22\n"),
    ("use.go", USE),
    ("host.go", HOST),
    ("conn.go", CONN),
    ("other.go", OTHER),
];

/// The records as `target file:line < registrar @ line`.
pub(super) fn records(graph: &CallGraph) -> Vec<String> {
    let rows = graph.go_registrations.iter().map(|row| {
        let (target, site) = (&row.target, &row.site);
        assert_eq!(target.name, "serve");
        format!(
            "{}:{} < {} @ {}",
            target.file, target.start_line, row.enclosing.name, site.line
        )
    });
    let mut rows: Vec<_> = rows.collect();
    rows.sort();
    rows
}

/// One change to the files, and the records after it.
pub(super) fn steps() -> Vec<(&'static str, String, Vec<&'static str>)> {
    let own = vec![
        "conn.go:5 < setup @ 4",
        "conn.go:5 < setup @ 5",
        "conn.go:5 < var all @ 8",
    ];
    vec![
        ("use.go", USE.into(), own.clone()),
        (
            "conn.go",
            CONN.replace("func", "\n\nfunc"),
            vec![
                "conn.go:7 < setup @ 4",
                "conn.go:7 < setup @ 5",
                "conn.go:7 < var all @ 8",
            ],
        ),
        ("conn.go", CONN.into(), own.clone()),
        // The type of the field.
        (
            "host.go",
            HOST.replace("*Conn", "*Other"),
            vec![
                "conn.go:5 < setup @ 5",
                "other.go:5 < setup @ 4",
                "other.go:5 < var all @ 8",
            ],
        ),
        ("host.go", HOST.into(), own.clone()),
        // A second implementer.
        (
            "other.go",
            OTHER.replace("int", ""),
            vec![
                "conn.go:5 < setup @ 4",
                "conn.go:5 < setup @ 5",
                "conn.go:5 < var all @ 8",
                "other.go:5 < setup @ 5",
            ],
        ),
        // The type loses the method and gets it from the embedded one.
        (
            "conn.go",
            "package p\n\ntype Conn struct{ Other }\n".into(),
            vec![
                "other.go:5 < setup @ 4",
                "other.go:5 < setup @ 5",
                "other.go:5 < var all @ 8",
            ],
        ),
        // A field that holds a function is no method.
        (
            "conn.go",
            "package p\n\ntype Conn struct{ serve func() }\n".into(),
            vec!["other.go:5 < setup @ 5"],
        ),
        ("other.go", OTHER.into(), vec![]),
        ("conn.go", CONN.into(), own),
    ]
}
