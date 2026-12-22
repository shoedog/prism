use crate::common::*;

#[test]
fn test_rust_provenance_stdin() {
    let source = r#"
fn get_input() -> String {
    let data = std::io::stdin().read_line();
    process(data)
}
"#;
    let path = "src/input.rs";
    let parsed = ParsedFile::parse(path, source, Language::Rust).unwrap();
    let mut files = BTreeMap::new();
    files.insert(path.to_string(), parsed);

    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([4]),
        }],
    };

    let result = algorithms::run_slicing_compat(
        &files,
        &diff,
        &SliceConfig::default().with_algorithm(SlicingAlgorithm::ProvenanceSlice),
        None,
    )
    .unwrap();

    assert!(
        !result.findings.is_empty(),
        "Provenance should detect std::io::stdin as user input source"
    );
    assert_eq!(
        result.findings[0].category.as_deref(),
        Some("untrusted_origin")
    );
}

#[test]
fn test_rust_provenance_diesel_query() {
    let source = r#"
fn get_users(conn: &PgConnection) {
    let results = diesel::sql_query("SELECT * FROM users").load(conn);
    process(results)
}
"#;
    let path = "src/db.rs";
    let parsed = ParsedFile::parse(path, source, Language::Rust).unwrap();
    let mut files = BTreeMap::new();
    files.insert(path.to_string(), parsed);

    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([4]),
        }],
    };

    let result = algorithms::run_slicing_compat(
        &files,
        &diff,
        &SliceConfig::default().with_algorithm(SlicingAlgorithm::ProvenanceSlice),
        None,
    )
    .unwrap();

    assert!(
        !result.findings.is_empty(),
        "Provenance should detect diesel:: as database source"
    );
    assert_eq!(
        result.findings[0].category.as_deref(),
        Some("untrusted_origin")
    );
}

#[test]
fn test_rust_provenance_env_var() {
    let source = r#"
fn get_config() {
    let val = std::env::var("DATABASE_URL");
    process(val)
}
"#;
    let path = "src/config.rs";
    let parsed = ParsedFile::parse(path, source, Language::Rust).unwrap();
    let mut files = BTreeMap::new();
    files.insert(path.to_string(), parsed);

    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([4]),
        }],
    };

    let result = algorithms::run_slicing_compat(
        &files,
        &diff,
        &SliceConfig::default().with_algorithm(SlicingAlgorithm::ProvenanceSlice),
        None,
    )
    .unwrap();

    assert!(
        !result.findings.is_empty(),
        "Provenance should detect std::env::var as environment source"
    );
    assert_eq!(
        result.findings[0].category.as_deref(),
        Some("untrusted_origin")
    );
}

#[test]
fn test_lua_provenance_io_read() {
    let source = r#"
function get_input()
    local data = io.read("*l")
    process(data)
end
"#;
    let path = "scripts/input.lua";
    let parsed = ParsedFile::parse(path, source, Language::Lua).unwrap();
    let mut files = BTreeMap::new();
    files.insert(path.to_string(), parsed);

    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([4]),
        }],
    };

    let result = algorithms::run_slicing_compat(
        &files,
        &diff,
        &SliceConfig::default().with_algorithm(SlicingAlgorithm::ProvenanceSlice),
        None,
    )
    .unwrap();

    assert!(
        !result.findings.is_empty(),
        "Provenance should detect Lua io.read as user input source"
    );
    assert_eq!(
        result.findings[0].category.as_deref(),
        Some("untrusted_origin")
    );
}

#[test]
fn test_lua_provenance_os_getenv() {
    let source = r#"
function get_path()
    local path = os.getenv("PATH")
    process(path)
end
"#;
    let path = "scripts/env.lua";
    let parsed = ParsedFile::parse(path, source, Language::Lua).unwrap();
    let mut files = BTreeMap::new();
    files.insert(path.to_string(), parsed);

    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([4]),
        }],
    };

    let result = algorithms::run_slicing_compat(
        &files,
        &diff,
        &SliceConfig::default().with_algorithm(SlicingAlgorithm::ProvenanceSlice),
        None,
    )
    .unwrap();

    assert!(
        !result.findings.is_empty(),
        "Provenance should detect Lua os.getenv as environment source"
    );
    assert_eq!(
        result.findings[0].category.as_deref(),
        Some("untrusted_origin")
    );
}

#[test]
fn test_lua_provenance_redis() {
    let source = r#"
function get_cached(key)
    local res = redis:get(key)
    process(res)
end
"#;
    let path = "scripts/cache.lua";
    let parsed = ParsedFile::parse(path, source, Language::Lua).unwrap();
    let mut files = BTreeMap::new();
    files.insert(path.to_string(), parsed);

    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([4]),
        }],
    };

    let result = algorithms::run_slicing_compat(
        &files,
        &diff,
        &SliceConfig::default().with_algorithm(SlicingAlgorithm::ProvenanceSlice),
        None,
    )
    .unwrap();

    assert!(
        !result.findings.is_empty(),
        "Provenance should detect Lua redis:get as database source"
    );
    assert_eq!(
        result.findings[0].category.as_deref(),
        Some("untrusted_origin")
    );
}

#[test]
fn test_cve_strcpy_overflow_provenance() {
    let source = r#"
#include <string.h>
#include <stdio.h>

void handle_request(void) {
    char buf[64];
    char dest[32];
    char *input = fgets(buf, sizeof(buf), stdin);
    strcpy(dest, input);
}
"#;

    let path = "src/handler.c";
    let parsed = ParsedFile::parse(path, source, Language::C).unwrap();
    let mut files = BTreeMap::new();
    files.insert(path.to_string(), parsed);

    // Diff touches fgets line — taint should trace input → strcpy
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([8]),
        }],
    };

    let taint_result = algorithms::run_slicing_compat(
        &files,
        &diff,
        &SliceConfig::default().with_algorithm(SlicingAlgorithm::Taint),
        None,
    )
    .unwrap();

    // Taint: fgets line → input → strcpy sink
    assert!(
        !taint_result.blocks.is_empty(),
        "Taint should include fgets and strcpy in the taint trace"
    );

    let prov_result = algorithms::run_slicing_compat(
        &files,
        &diff,
        &SliceConfig::default().with_algorithm(SlicingAlgorithm::ProvenanceSlice),
        None,
    )
    .unwrap();

    // Provenance: fgets → UserInput origin
    assert!(
        !prov_result.findings.is_empty(),
        "Provenance should classify fgets as user_input origin"
    );
}

#[test]
fn test_provenance_with_field_access() {
    // Provenance should track origins through field-qualified variables.
    let source = r#"
#include <stdio.h>
void handle(struct request *req) {
    req->data = fgets(buf, sizeof(buf), stdin);
    process(req->data);
}
"#;
    let path = "src/req.c";
    let parsed = ParsedFile::parse(path, source, Language::C).unwrap();
    let mut files = BTreeMap::new();
    files.insert(path.to_string(), parsed);

    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([4]),
        }],
    };

    let result = algorithms::run_slicing_compat(
        &files,
        &diff,
        &SliceConfig::default().with_algorithm(SlicingAlgorithm::ProvenanceSlice),
        None,
    )
    .unwrap();

    // Provenance should detect fgets/stdin as a user_input source
    // via the base name match on all_defs_of
    assert!(
        !result.blocks.is_empty(),
        "Provenance should produce blocks when source is assigned through field access"
    );
}

#[test]
fn test_provenance_slice_javascript() {
    let source = "function handler(req, res) {\n    const token = req.headers.authorization;\n    const userId = parseToken(token);\n    const data = db.query(userId);\n    res.json(data);\n}\n";
    let path = "handler.js";
    let parsed = ParsedFile::parse(path, source, Language::JavaScript).unwrap();
    let mut files = BTreeMap::new();
    files.insert(path.to_string(), parsed);
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([2, 3]),
        }],
    };
    let result = algorithms::run_slicing_compat(
        &files,
        &diff,
        &SliceConfig::default().with_algorithm(SlicingAlgorithm::ProvenanceSlice),
        None,
    )
    .unwrap();
    assert_eq!(result.algorithm, SlicingAlgorithm::ProvenanceSlice);
}

#[test]
fn test_provenance_slice_python_traces_user_input() {
    let source = r#"
def handle(request):
    name = request.form.get("name")
    greeting = "Hello " + name
    return greeting
"#;
    let path = "app.py";
    let parsed = ParsedFile::parse(path, source, Language::Python).unwrap();
    let mut files = BTreeMap::new();
    files.insert(path.to_string(), parsed);

    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([3, 4]),
        }],
    };

    let result = algorithms::run_slicing_compat(
        &files,
        &diff,
        &SliceConfig::default().with_algorithm(SlicingAlgorithm::ProvenanceSlice),
        None,
    )
    .unwrap();
    assert!(
        !result.blocks.is_empty(),
        "Provenance should trace user input origin"
    );

    // Should include the form.get line as a user input source
    let all_lines: BTreeSet<usize> = result
        .blocks
        .iter()
        .flat_map(|b| b.file_line_map.values())
        .flat_map(|m| m.keys())
        .copied()
        .collect();
    assert!(
        all_lines.contains(&3),
        "Provenance should include form.get line (3). Got: {:?}",
        all_lines
    );
}

// === Tier 3: Provenance — C++ (item 14) ===

#[test]
fn test_cpp_provenance_cin_user_input() {
    let source = r#"
#include <iostream>
#include <string>

std::string get_name() {
    std::string name;
    std::cin >> name;
    return name;
}
"#;
    let path = "src/input.cpp";
    let parsed = ParsedFile::parse(path, source, Language::Cpp).unwrap();
    let mut files = BTreeMap::new();
    files.insert(path.to_string(), parsed);

    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([7]),
        }],
    };

    let result = algorithms::run_slicing_compat(
        &files,
        &diff,
        &SliceConfig::default().with_algorithm(SlicingAlgorithm::ProvenanceSlice),
        None,
    )
    .unwrap();

    assert!(
        !result.findings.is_empty() || !result.blocks.is_empty(),
        "Provenance should detect C++ std::cin as user input source"
    );
}

#[test]
fn test_cpp_provenance_getenv() {
    let source = r#"
#include <cstdlib>

std::string get_config_path() {
    const char* path = getenv("CONFIG_PATH");
    return std::string(path);
}
"#;
    let path = "src/config.cpp";
    let parsed = ParsedFile::parse(path, source, Language::Cpp).unwrap();
    let mut files = BTreeMap::new();
    files.insert(path.to_string(), parsed);

    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([5]),
        }],
    };

    let result = algorithms::run_slicing_compat(
        &files,
        &diff,
        &SliceConfig::default().with_algorithm(SlicingAlgorithm::ProvenanceSlice),
        None,
    )
    .unwrap();

    assert!(
        !result.findings.is_empty() || !result.blocks.is_empty(),
        "Provenance should detect C++ getenv() as environment source"
    );
}

#[test]
fn test_cpp_provenance_recv_network() {
    let source = r#"
#include <sys/socket.h>

int handle_client(int sockfd) {
    char buffer[1024];
    int n = recv(sockfd, buffer, sizeof(buffer), 0);
    process(buffer, n);
    return 0;
}
"#;
    let path = "src/server.cpp";
    let parsed = ParsedFile::parse(path, source, Language::Cpp).unwrap();
    let mut files = BTreeMap::new();
    files.insert(path.to_string(), parsed);

    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([6]),
        }],
    };

    let result = algorithms::run_slicing_compat(
        &files,
        &diff,
        &SliceConfig::default().with_algorithm(SlicingAlgorithm::ProvenanceSlice),
        None,
    )
    .unwrap();

    assert!(
        !result.findings.is_empty() || !result.blocks.is_empty(),
        "Provenance should detect C++ recv() as network input source"
    );
}

/// The `(line, variable, origin)` of every provenance finding of one diff over a single file.
fn provenance_findings(
    path: &str,
    language: Language,
    source: &str,
    diff_lines: &[usize],
) -> Vec<(usize, String, String)> {
    let parsed = ParsedFile::parse(path, source, language).unwrap();
    let mut files = BTreeMap::new();
    files.insert(path.to_string(), parsed);
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: diff_lines.iter().copied().collect(),
        }],
    };
    let result = algorithms::run_slicing_compat(
        &files,
        &diff,
        &SliceConfig::default().with_algorithm(SlicingAlgorithm::ProvenanceSlice),
        None,
    )
    .unwrap();
    result
        .findings
        .iter()
        .map(|finding| {
            let (var, tail) = finding
                .description
                .strip_prefix("variable '")
                .and_then(|rest| rest.split_once("' has "))
                .unwrap();
            let origin = tail.split_once(" origin:").unwrap().0;
            (finding.line, var.to_string(), origin.to_string())
        })
        .collect()
}

#[test]
fn test_provenance_js_formal_on_the_signature_line_is_a_function_param() {
    let found = provenance_findings(
        "handler.js",
        Language::JavaScript,
        "function handler(payload) {\n  return payload.size;\n}\n",
        &[2],
    );
    assert!(
        found.contains(&(2, "payload".into(), "function_param".into())),
        "a formal named on the signature line is a function_param origin: {found:?}"
    );
}

#[test]
fn test_provenance_js_formal_on_a_later_signature_line_is_no_origin() {
    // The heuristic reads the first line of the function only, so a formal listed on a later
    // line of a multi-line signature has no origin.
    let found = provenance_findings(
        "handler.js",
        Language::JavaScript,
        "function handler(\n  payload\n) {\n  return payload.size;\n}\n",
        &[4],
    );
    assert!(
        !found.iter().any(|(_, var, _)| var == "payload"),
        "no origin for a formal outside the signature's first line: {found:?}"
    );
}

#[test]
fn test_provenance_js_local_named_in_the_body_is_not_a_formal() {
    // `inner` occurs in the function's text but not on its signature line, and its value comes
    // from an unclassified call, so nothing is reported for it.
    let found = provenance_findings(
        "handler.js",
        Language::JavaScript,
        "function handler() {\n  const inner = compute();\n  return inner;\n}\n",
        &[3],
    );
    assert!(
        !found.iter().any(|(_, var, _)| var == "inner"),
        "a local with an unclassified value has no origin: {found:?}"
    );
}

#[test]
fn test_provenance_js_module_level_read_of_an_unclassified_value_has_no_origin() {
    // Module-level code has no enclosing function for the formal heuristic to consult.
    let found = provenance_findings(
        "page.js",
        Language::JavaScript,
        "const total = compute();\nshow(total);\n",
        &[2],
    );
    assert!(
        !found.iter().any(|(_, var, _)| var == "total"),
        "no origin for a module-level read of an unclassified value: {found:?}"
    );
}
