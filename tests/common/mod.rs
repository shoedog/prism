// Shared test helpers and fixture generators used across test files.

#![allow(dead_code)]
// This module is compiled into every umbrella test target, and each target uses a
// different subset of the re-exports below — an import unused by one target is load
// bearing for another, so the warning is suppressed rather than the import removed.
#![allow(unused_imports)]

pub mod dfg_cases;
pub mod dfg_roundtrip;
mod dfg_views;
pub mod fixture_corpus;
pub use dfg_views::dfg_labels;

pub use prism::access_path::AccessPath;
pub use prism::ast::ParsedFile;
pub use prism::call_graph::CallGraph;
pub use prism::cpg::{CodePropertyGraph, CpgContext};
pub use prism::data_flow::DataFlowGraph;
pub use prism::diff::{DiffInfo, DiffInput, ModifyType};
pub use prism::languages::Language;
pub use prism::slice::{
    DiagramWarning, DiagramWarningKind, MultiSliceResult, SliceConfig, SliceFinding, SliceResult,
    SlicingAlgorithm,
};
pub use prism_review::algorithms;
pub use prism_review::output;
pub use prism_review::output::{to_review_output, MultiReviewOutput};
pub use std::collections::{BTreeMap, BTreeSet};
pub use std::path::Path;
pub use tempfile::TempDir;

pub fn build_cpg(file: &str, src: &str, lang: Language) -> CodePropertyGraph {
    let parsed = ParsedFile::parse(file, src, lang).unwrap();
    let mut files = BTreeMap::new();
    files.insert(file.to_string(), parsed);
    CodePropertyGraph::build(&files)
}

pub fn build_python_cpg(src: &str) -> CodePropertyGraph {
    build_cpg("test.py", src, Language::Python)
}

pub fn build_rust_cpg(src: &str) -> CodePropertyGraph {
    build_cpg("test.rs", src, Language::Rust)
}

pub fn test_py() -> &'static str {
    "test.py"
}

pub fn test_rs() -> &'static str {
    "test.rs"
}

/// nodes_at(file,line), Variable nodes only, sorted by (start_byte,end_byte,access,index),
/// formatted "{def|use}:{path.base}". The RAW production order is asserted separately (Task 5).
pub fn same_line_var_byte_order(cpg: &CodePropertyGraph, file: &str, line: usize) -> Vec<String> {
    use prism::cpg::{CpgNode, VarAccess};
    let mut ns: Vec<_> = cpg
        .nodes_at(file, line)
        .into_iter()
        .filter_map(|n| match cpg.node(n) {
            CpgNode::Variable {
                path,
                access,
                start_byte,
                end_byte,
                ..
            } => Some((
                *start_byte,
                *end_byte,
                matches!(access, VarAccess::Use),
                format!(
                    "{}:{}",
                    if matches!(access, VarAccess::Def) {
                        "def"
                    } else {
                        "use"
                    },
                    path.base
                ),
            )),
            _ => None,
        })
        .collect();
    ns.sort_by(|a, b| (a.0, a.1, a.2).cmp(&(b.0, b.1, b.2)));
    ns.into_iter().map(|t| t.3).collect()
}

/// All CpgNode byte spans as a stable sorted dump (for cache/determinism round-trip).
pub fn node_byte_dump(cpg: &CodePropertyGraph) -> Vec<String> {
    use prism::cpg::CpgNode;
    let mut out: Vec<String> = cpg
        .node_indices()
        .map(|n| match cpg.node(n) {
            CpgNode::Function {
                name,
                start_byte,
                end_byte,
                ..
            } => format!("fn {name} [{start_byte},{end_byte})"),
            CpgNode::Variable {
                path,
                function,
                line,
                start_byte,
                end_byte,
                ..
            } => {
                format!(
                    "var {function}:{line}:{} [{start_byte},{end_byte})",
                    path.base
                )
            }
            CpgNode::Statement {
                line,
                start_byte,
                end_byte,
                ..
            } => format!("stmt {line} [{start_byte},{end_byte})"),
            CpgNode::ReturnValue {
                function,
                line,
                child_slot,
                start_byte,
                end_byte,
                ..
            } => format!("return {function}:{line}:{child_slot} [{start_byte},{end_byte})"),
        })
        .collect();
    out.sort();
    out
}

pub fn arg_binds(cpg: &CodePropertyGraph, arg_name: &str, param_name: &str) -> bool {
    use prism::cpg::{CpgEdge, CpgNode, VarAccess};

    cpg.graph.edge_indices().any(|edge| {
        matches!(cpg.graph[edge], CpgEdge::DataFlow(_))
            && cpg
                .graph
                .edge_endpoints(edge)
                .map(|(source, target)| {
                    matches!(
                        cpg.node(source),
                        CpgNode::Variable {
                            path,
                            access: VarAccess::Use,
                            ..
                        } if path.base == arg_name
                    ) && matches!(
                        cpg.node(target),
                        CpgNode::Variable {
                            path,
                            access: VarAccess::Def,
                            ..
                        } if path.base == param_name
                    )
                })
                .unwrap_or(false)
    })
}

/// Panics if any `diagram_warnings` entry is a bug-class warning.
///
/// Use this in algorithm tests after running a slice to assert that the
/// diagram rendering pipeline produced no structural bugs (dangling edges,
/// duplicate node IDs, etc.).
pub fn assert_no_diagram_bugs(result: &prism::slice::SliceResult) {
    let bugs: Vec<_> = result
        .diagram_warnings
        .iter()
        .filter(|w| w.kind.is_bug())
        .collect();
    assert!(
        bugs.is_empty(),
        "diagram bugs in {}: {:#?}",
        result.algorithm.name(),
        bugs
    );
}

pub fn make_python_test() -> (
    BTreeMap<String, ParsedFile>,
    BTreeMap<String, String>,
    DiffInput,
) {
    let source = r#"
import os

GLOBAL_VAR = 42

def calculate(x, y):
    total = x + y
    if total > 10:
        result = total * 2
        print(result)
    else:
        result = total
    return result

def helper(val):
    return val + GLOBAL_VAR

def process(data):
    filtered = [d for d in data if d > 0]
    total = calculate(filtered[0], filtered[1])
    extra = helper(total)
    return extra
"#;

    let path = "src/calc.py";
    let parsed = ParsedFile::parse(path, source, Language::Python).unwrap();
    let mut files = BTreeMap::new();
    let mut sources = BTreeMap::new();
    files.insert(path.to_string(), parsed);
    sources.insert(path.to_string(), source.to_string());

    // Diff: lines 7 (total = x + y) and 9 (result = total * 2) were changed
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([7, 9]),
        }],
    };

    (files, sources, diff)
}

pub fn make_javascript_test() -> (
    BTreeMap<String, ParsedFile>,
    BTreeMap<String, String>,
    DiffInput,
) {
    let source = r#"
function fetchData(url, options) {
    const headers = options.headers || {};
    const timeout = options.timeout || 5000;

    if (timeout > 10000) {
        throw new Error("Timeout too long");
    }

    const response = fetch(url, { headers, timeout });
    const data = response.json();

    if (data.error) {
        console.error(data.error);
        return null;
    }

    return data.result;
}

function processItems(items) {
    const results = [];
    for (const item of items) {
        const processed = fetchData(item.url, item.options);
        if (processed) {
            results.push(processed);
        }
    }
    return results;
}
"#;

    let path = "src/api.js";
    let parsed = ParsedFile::parse(path, source, Language::JavaScript).unwrap();
    let mut files = BTreeMap::new();
    let mut sources = BTreeMap::new();
    files.insert(path.to_string(), parsed);
    sources.insert(path.to_string(), source.to_string());

    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([10, 11]),
        }],
    };

    (files, sources, diff)
}

pub fn make_go_test() -> (
    BTreeMap<String, ParsedFile>,
    BTreeMap<String, String>,
    DiffInput,
) {
    let source = r#"package main

import "fmt"

func sum(numbers []int) int {
	total := 0
	for _, n := range numbers {
		if n > 0 {
			total += n
		}
	}
	return total
}

func main() {
	data := []int{1, -2, 3, -4, 5}
	result := sum(data)
	fmt.Println(result)
}
"#;

    let path = "main.go";
    let parsed = ParsedFile::parse(path, source, Language::Go).unwrap();
    let mut files = BTreeMap::new();
    let mut sources = BTreeMap::new();
    files.insert(path.to_string(), parsed);
    sources.insert(path.to_string(), source.to_string());

    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([9]),
        }],
    };

    (files, sources, diff)
}

pub fn make_java_test() -> (
    BTreeMap<String, ParsedFile>,
    BTreeMap<String, String>,
    DiffInput,
) {
    let source = r#"public class Calculator {
    private int accumulator = 0;

    public int add(int a, int b) {
        int sum = a + b;
        accumulator += sum;
        return sum;
    }

    public int getAccumulator() {
        return accumulator;
    }

    public void reset() {
        accumulator = 0;
    }
}
"#;

    let path = "Calculator.java";
    let parsed = ParsedFile::parse(path, source, Language::Java).unwrap();
    let mut files = BTreeMap::new();
    let mut sources = BTreeMap::new();
    files.insert(path.to_string(), parsed);
    sources.insert(path.to_string(), source.to_string());

    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([5, 6]),
        }],
    };

    (files, sources, diff)
}

pub fn make_typescript_test() -> (
    BTreeMap<String, ParsedFile>,
    BTreeMap<String, String>,
    DiffInput,
) {
    let source = r#"
interface Config {
    baseUrl: string;
    retries: number;
}

function createClient(config: Config) {
    const url = config.baseUrl;
    const maxRetries = config.retries;

    async function request(path: string): Promise<any> {
        let attempts = 0;
        while (attempts < maxRetries) {
            attempts += 1;
            try {
                const response = await fetch(url + path);
                return response.json();
            } catch (e) {
                if (attempts >= maxRetries) throw e;
            }
        }
    }

    return { request };
}
"#;

    let path = "src/client.ts";
    let parsed = ParsedFile::parse(path, source, Language::TypeScript).unwrap();
    let mut files = BTreeMap::new();
    let mut sources = BTreeMap::new();
    files.insert(path.to_string(), parsed);
    sources.insert(path.to_string(), source.to_string());

    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([14, 16, 17]),
        }],
    };

    (files, sources, diff)
}

// ── Shared fixture helpers ──

pub fn make_c_test() -> (
    BTreeMap<String, ParsedFile>,
    BTreeMap<String, String>,
    DiffInput,
) {
    let source = r#"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define MAX_BUF_SIZE 256

typedef struct {
    char *name;
    int id;
    int active;
} device_t;

device_t *create_device(const char *name, int id) {
    device_t *dev = malloc(sizeof(device_t));
    if (dev == NULL) {
        return NULL;
    }
    dev->name = strdup(name);
    dev->id = id;
    dev->active = 1;
    return dev;
}

void destroy_device(device_t *dev) {
    if (dev != NULL) {
        free(dev->name);
        free(dev);
    }
}

int process_packet(const char *buf, size_t len) {
    char local_buf[MAX_BUF_SIZE];
    int result = 0;

    memcpy(local_buf, buf, len);
    local_buf[len] = '\0';

    if (strlen(local_buf) > 10) {
        result = atoi(local_buf);
    }

    return result;
}

int handle_request(const char *input, size_t input_len) {
    device_t *dev = create_device(input, 42);
    if (dev == NULL) {
        return -1;
    }

    int status = process_packet(input, input_len);

    if (status < 0) {
        return status;
    }

    destroy_device(dev);
    return status;
}

void bulk_process(const char **inputs, int count) {
    for (int i = 0; i < count; i++) {
        int result = handle_request(inputs[i], strlen(inputs[i]));
        if (result < 0) {
            fprintf(stderr, "Error processing input %d\n", i);
        }
    }
}
"#;

    let path = "src/device.c";
    let parsed = ParsedFile::parse(path, source, Language::C).unwrap();
    let mut files = BTreeMap::new();
    let mut sources = BTreeMap::new();
    files.insert(path.to_string(), parsed);
    sources.insert(path.to_string(), source.to_string());

    // Diff: process_packet function modified (lines 34-44: the buffer handling code)
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([36, 37, 38]),
        }],
    };

    (files, sources, diff)
}

pub fn make_c_multifile_test() -> (
    BTreeMap<String, ParsedFile>,
    BTreeMap<String, String>,
    DiffInput,
) {
    let device_source = r#"
#include "device.h"
#include <stdlib.h>
#include <string.h>

device_t *create_device(const char *name, int id) {
    device_t *dev = malloc(sizeof(device_t));
    dev->name = strdup(name);
    dev->id = id;
    return dev;
}

void destroy_device(device_t *dev) {
    free(dev->name);
    free(dev);
}

int get_device_status(device_t *dev) {
    return dev->active;
}
"#;

    let handler_source = r#"
#include "device.h"
#include <stdio.h>

int handle_create(const char *name) {
    device_t *dev = create_device(name, 1);
    int status = get_device_status(dev);
    printf("Device status: %d\n", status);
    return status;
}

int handle_batch(const char **names, int count) {
    for (int i = 0; i < count; i++) {
        handle_create(names[i]);
    }
    return 0;
}
"#;

    let mut files = BTreeMap::new();
    let mut sources = BTreeMap::new();

    let dev_parsed = ParsedFile::parse("src/device.c", device_source, Language::C).unwrap();
    let handler_parsed = ParsedFile::parse("src/handler.c", handler_source, Language::C).unwrap();

    files.insert("src/device.c".to_string(), dev_parsed);
    files.insert("src/handler.c".to_string(), handler_parsed);
    sources.insert("src/device.c".to_string(), device_source.to_string());
    sources.insert("src/handler.c".to_string(), handler_source.to_string());

    // Diff: create_device modified (return type change, error handling change)
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: "src/device.c".to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([7, 8, 9]),
        }],
    };

    (files, sources, diff)
}

pub fn make_cpp_test() -> (
    BTreeMap<String, ParsedFile>,
    BTreeMap<String, String>,
    DiffInput,
) {
    let source = r#"
#include <string>
#include <vector>
#include <memory>
#include <mutex>
#include <stdexcept>

class DeviceManager {
private:
    std::vector<std::string> devices;
    std::mutex mtx;
    int max_devices;

public:
    DeviceManager(int max) : max_devices(max) {}

    ~DeviceManager() {
        devices.clear();
    }

    bool add_device(const std::string& name) {
        std::lock_guard<std::mutex> lock(mtx);
        if (devices.size() >= max_devices) {
            return false;
        }
        devices.push_back(name);
        return true;
    }

    std::string get_device(int index) {
        if (index < 0 || index >= devices.size()) {
            throw std::out_of_range("Invalid device index");
        }
        return devices[index];
    }

    int count() const {
        return devices.size();
    }

    std::string serialize() {
        std::string result = "{";
        for (size_t i = 0; i < devices.size(); i++) {
            result += "\"" + devices[i] + "\"";
            if (i < devices.size() - 1) {
                result += ",";
            }
        }
        result += "}";
        return result;
    }
};

int process_devices(DeviceManager& mgr, const std::vector<std::string>& names) {
    int added = 0;
    for (const auto& name : names) {
        if (mgr.add_device(name)) {
            added++;
        }
    }
    return added;
}
"#;

    let path = "src/device_manager.cpp";
    let parsed = ParsedFile::parse(path, source, Language::Cpp).unwrap();
    let mut files = BTreeMap::new();
    let mut sources = BTreeMap::new();
    files.insert(path.to_string(), parsed);
    sources.insert(path.to_string(), source.to_string());

    // Diff: add_device and get_device methods modified
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([23, 24, 25, 33, 34]),
        }],
    };

    (files, sources, diff)
}

pub fn make_snmp_overflow_test() -> (BTreeMap<String, ParsedFile>, DiffInput) {
    let source = r#"
#include <stdint.h>
#include <string.h>

void handle_snmp_set(uint8_t *pdu, size_t pdu_len) {
    char community[64];
    size_t community_len = pdu[7];
    memcpy(community, pdu + 8, community_len);
    if (strcmp(community, "public") == 0) {
        process_set_request(pdu + 8 + community_len, pdu_len - 8 - community_len);
    }
}
"#;

    let path = "tests/fixtures/c/snmp_overflow.c";
    let parsed = ParsedFile::parse(path, source, Language::C).unwrap();
    let mut files = BTreeMap::new();
    files.insert(path.to_string(), parsed);

    // Diff: lines 7-8 (community_len extraction and memcpy without bounds check)
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([7, 8]),
        }],
    };

    (files, diff)
}

pub fn make_double_free_test() -> (BTreeMap<String, ParsedFile>, DiffInput) {
    let source = r#"
#include <stdlib.h>
#include <string.h>
#include <stdint.h>

typedef struct {
    uint8_t *payload;
    size_t len;
} frame_t;

void process_frame(uint8_t *raw, size_t len) {
    frame_t *frame = malloc(sizeof(frame_t));
    frame->payload = malloc(len);
    memcpy(frame->payload, raw, len);

    if (validate_header(frame) < 0) {
        free(frame->payload);
        free(frame);
        goto cleanup;
    }

    dispatch_frame(frame);
    return;

cleanup:
    free(frame->payload);
    free(frame);
}
"#;

    let path = "tests/fixtures/c/double_free.c";
    let parsed = ParsedFile::parse(path, source, Language::C).unwrap();
    let mut files = BTreeMap::new();
    files.insert(path.to_string(), parsed);

    // Diff: the cleanup label and double free
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([17, 18, 25, 26]),
        }],
    };

    (files, diff)
}

pub fn make_ring_overflow_test() -> (BTreeMap<String, ParsedFile>, DiffInput) {
    let source = r#"
#include <stdint.h>
#include <string.h>

#define RING_SIZE 256
static uint8_t ring_buf[RING_SIZE];
static volatile int write_idx = 0;

void ring_write(uint8_t *data, int count) {
    memcpy(ring_buf + write_idx, data, count);
    write_idx += count;
}
"#;

    let path = "tests/fixtures/c/ring_overflow.c";
    let parsed = ParsedFile::parse(path, source, Language::C).unwrap();
    let mut files = BTreeMap::new();
    files.insert(path.to_string(), parsed);

    // Diff: the memcpy and write_idx update (no bounds check)
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([10, 11]),
        }],
    };

    (files, diff)
}

pub fn make_timer_uaf_test() -> (BTreeMap<String, ParsedFile>, DiffInput) {
    let source = r#"
#include <stdlib.h>

struct timer_ctx {
    void (*callback)(void *);
    void *data;
    int active;
};

void cancel_timer(struct timer_ctx *timer) {
    timer->active = 0;
    free(timer->data);
}

void timer_tick(struct timer_ctx *timer) {
    if (timer->active) {
        timer->callback(timer->data);
    }
}
"#;

    let path = "tests/fixtures/c/timer_uaf.c";
    let parsed = ParsedFile::parse(path, source, Language::C).unwrap();
    let mut files = BTreeMap::new();
    files.insert(path.to_string(), parsed);

    // Diff: the free(timer->data) line (potential UAF)
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([11, 12]),
        }],
    };

    (files, diff)
}

pub fn make_large_function_test() -> (BTreeMap<String, ParsedFile>, DiffInput) {
    let source = include_str!("../fixtures/c/large_function.c");

    let path = "tests/fixtures/c/large_function.c";
    let parsed = ParsedFile::parse(path, source, Language::C).unwrap();
    let mut files = BTreeMap::new();
    files.insert(path.to_string(), parsed);

    // Diff: line 131 (sum += ch->buf[i])
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([131]),
        }],
    };

    (files, diff)
}

pub fn make_deep_switch_test() -> (BTreeMap<String, ParsedFile>, DiffInput) {
    let source = include_str!("../fixtures/c/deep_switch.c");

    let path = "tests/fixtures/c/deep_switch.c";
    let parsed = ParsedFile::parse(path, source, Language::C).unwrap();
    let mut files = BTreeMap::new();
    files.insert(path.to_string(), parsed);

    // Diff: lines 66-67 (bounds check for msg->len)
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([66, 67]),
        }],
    };

    (files, diff)
}

pub fn create_temp_git_repo(filename: &str, contents: &[&str]) -> TempDir {
    let tmp = TempDir::new().unwrap();

    std::process::Command::new("git")
        .args(["init"])
        .current_dir(tmp.path())
        .output()
        .unwrap();
    std::process::Command::new("git")
        .args(["config", "user.email", "test@test.com"])
        .current_dir(tmp.path())
        .output()
        .unwrap();
    std::process::Command::new("git")
        .args(["config", "user.name", "Test"])
        .current_dir(tmp.path())
        .output()
        .unwrap();
    std::process::Command::new("git")
        .args(["config", "commit.gpgsign", "false"])
        .current_dir(tmp.path())
        .output()
        .unwrap();

    for (i, content) in contents.iter().enumerate() {
        std::fs::write(tmp.path().join(filename), content).unwrap();
        std::process::Command::new("git")
            .args(["add", filename])
            .current_dir(tmp.path())
            .output()
            .unwrap();
        std::process::Command::new("git")
            .args(["commit", "-m", &format!("commit {}", i)])
            .current_dir(tmp.path())
            .output()
            .unwrap();
    }

    tmp
}

pub fn make_tsx_test() -> (
    BTreeMap<String, ParsedFile>,
    BTreeMap<String, String>,
    DiffInput,
) {
    let source = r#"
import React, { useState, useEffect } from 'react';

interface Props {
    userId: string;
    onLoad: (data: UserData) => void;
}

function UserProfile({ userId, onLoad }: Props) {
    const [user, setUser] = useState<UserData | null>(null);
    const [loading, setLoading] = useState(true);

    useEffect(() => {
        fetchUser(userId).then(data => {
            setUser(data);
            setLoading(false);
            onLoad(data);
        });
    }, [userId, onLoad]);

    if (loading) return <Spinner size="large" />;

    return (
        <div className="profile">
            <Avatar src={user.avatar} alt={user.name} />
            <h1>{user.name}</h1>
            <ContactList contacts={user.contacts} />
        </div>
    );
}

function fetchUser(id: string): Promise<UserData> {
    return fetch(`/api/users/${id}`).then(res => res.json());
}
"#;

    let path = "src/UserProfile.tsx";
    let parsed = ParsedFile::parse(path, source, Language::Tsx).unwrap();
    let mut files = BTreeMap::new();
    let mut sources = BTreeMap::new();
    files.insert(path.to_string(), parsed);
    sources.insert(path.to_string(), source.to_string());

    // Diff: lines 13-14 (useEffect callback body)
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([14, 15]),
        }],
    };

    (files, sources, diff)
}

pub fn make_terraform_test() -> (
    BTreeMap<String, ParsedFile>,
    BTreeMap<String, String>,
    DiffInput,
) {
    let source = r#"
variable "allowed_cidrs" {
  description = "CIDRs allowed to access the service"
  type        = list(string)
}

variable "instance_type" {
  default = "t3.micro"
}

locals {
  merged_cidrs = concat(var.allowed_cidrs, ["10.0.0.0/8"])
  env_name     = "production"
}

resource "aws_security_group" "web" {
  name = "web-${local.env_name}"

  ingress {
    from_port   = 443
    to_port     = 443
    protocol    = "tcp"
    cidr_blocks = local.merged_cidrs
  }
}

resource "aws_instance" "web" {
  ami           = "ami-0123456789abcdef0"
  instance_type = var.instance_type
  user_data     = "startup-script"

  vpc_security_group_ids = [aws_security_group.web.id]
}

output "instance_ip" {
  value = aws_instance.web.public_ip
}
"#;

    let path = "main.tf";
    let parsed = ParsedFile::parse(path, source, Language::Terraform).unwrap();
    let mut files = BTreeMap::new();
    let mut sources = BTreeMap::new();
    files.insert(path.to_string(), parsed);
    sources.insert(path.to_string(), source.to_string());

    // Diff: the cidr_blocks line and user_data line were changed
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([24, 32]),
        }],
    };

    (files, sources, diff)
}

pub fn make_bash_test() -> (
    BTreeMap<String, ParsedFile>,
    BTreeMap<String, String>,
    DiffInput,
) {
    let source = "#!/bin/bash\n\nLOG_DIR=\"/var/log/myapp\"\n\nsetup_dirs() {\n    mkdir -p \"$LOG_DIR\"\n    chmod 755 \"$LOG_DIR\"\n}\n\nprocess_input() {\n    local input=\"$1\"\n    local output_file=\"$2\"\n\n    if [ -z \"$input\" ]; then\n        echo \"Error: no input\" >&2\n        return 1\n    fi\n\n    cat \"$input\" > \"$output_file\"\n    echo \"Processed: $input\"\n}\n\ncleanup() {\n    local tmpfile=$(mktemp)\n    echo \"cleaning up\" > \"$tmpfile\"\n    rm -f \"$tmpfile\"\n}\n\nmain() {\n    setup_dirs\n    process_input \"$1\" \"$2\"\n    cleanup\n}\n\nmain \"$@\"\n";

    let path = "scripts/deploy.sh";
    let parsed = ParsedFile::parse(path, source, Language::Bash).unwrap();
    let mut files = BTreeMap::new();
    let mut sources = BTreeMap::new();
    files.insert(path.to_string(), parsed);
    sources.insert(path.to_string(), source.to_string());

    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([19, 20]),
        }],
    };

    (files, sources, diff)
}

fn evidence_parsed_files(sources: &[(&str, &str)]) -> BTreeMap<String, ParsedFile> {
    sources
        .iter()
        .map(|(path, source)| {
            (
                (*path).to_string(),
                ParsedFile::parse(path, source, Language::from_path(path).unwrap()).unwrap(),
            )
        })
        .collect()
}

fn evidence_diff(file: &str, line: usize) -> DiffInput {
    DiffInput {
        files: vec![DiffInfo {
            file_path: file.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([line]),
        }],
    }
}

fn evidence_run(
    files: &BTreeMap<String, ParsedFile>,
    diff: &DiffInput,
    algorithm: SlicingAlgorithm,
) -> SliceResult {
    algorithms::run_slicing_compat(
        files,
        diff,
        &SliceConfig::default().with_algorithm(algorithm),
        None,
    )
    .unwrap()
}

fn evidence_at<'a>(
    result: &'a SliceResult,
    category: &str,
    needle: &str,
    line: Option<usize>,
) -> &'a prism::finding_confidence::EvidencePath {
    assert_eq!(
        result.findings.len(),
        result.evidence.len(),
        "unaligned evidence"
    );
    let index = result
        .findings
        .iter()
        .position(|finding| {
            finding.category.as_deref() == Some(category)
                && finding.description.contains(needle)
                && line.is_none_or(|line| finding.line == line)
        })
        .unwrap_or_else(|| panic!("missing {category}/{needle}: {:?}", result.findings));
    result.evidence[index]
        .as_ref()
        .unwrap_or_else(|| panic!("missing evidence for {:?}", result.findings[index]))
}

fn evidence_at_file<'a>(
    result: &'a SliceResult,
    file: &str,
    category: &str,
    needle: &str,
    line: usize,
) -> &'a prism::finding_confidence::EvidencePath {
    assert_eq!(
        result.findings.len(),
        result.evidence.len(),
        "unaligned evidence"
    );
    let index = result
        .findings
        .iter()
        .position(|finding| {
            finding.file == file
                && finding.category.as_deref() == Some(category)
                && finding.description.contains(needle)
                && finding.line == line
        })
        .unwrap_or_else(|| {
            panic!(
                "missing {file}:{line} {category}/{needle}: {:?}",
                result.findings
            )
        });
    result.evidence[index]
        .as_ref()
        .unwrap_or_else(|| panic!("missing evidence for {:?}", result.findings[index]))
}

pub fn assert_name_based_fallback_records_unlabeled_evidence() {
    use prism::finding_confidence::{
        classify_with_evidence, FindingConfidence, FindingTier, ParseQuality,
    };

    // `global` keeps this one-node owner RD-unavailable (#1085 certificate refusal).
    let source = "def f():\n    global q; value = source()\n";
    let files = BTreeMap::from([(
        "fallback.py".to_string(),
        ParsedFile::parse("fallback.py", source, Language::Python).unwrap(),
    )]);
    let ctx = CpgContext::build(&files, None);
    assert!(
        ctx.cpg.dfg.edges().is_empty(),
        "fixture must leave the DFG unavailable"
    );
    assert_eq!(
        ctx.cpg.dfg.rd_function_stats()["fallback.py"].functions_without_cfg,
        1,
        "fixture must exercise the RD Unavailable path"
    );
    let parsed = &files["fallback.py"];
    let function = parsed.enclosing_function(2).unwrap();
    let lines = BTreeSet::from([2]);
    let config = SliceConfig::default().with_algorithm(SlicingAlgorithm::LeftFlow);
    let core = algorithms::left_flow::left_flow_core(
        &ctx,
        "fallback.py",
        &function,
        1,
        2,
        &lines,
        &config,
        "leftflow",
    );

    assert!(
        !core.fallback_evidence.is_empty(),
        "fixture must execute fallback"
    );
    for evidence in &core.fallback_evidence {
        assert!(evidence.crossed_unlabeled && evidence.hops.is_empty());
        assert_eq!(
            classify_with_evidence("leftflow", ParseQuality::Clean, evidence),
            (FindingConfidence::Unlabeled, FindingTier::Candidate)
        );
    }

    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: "fallback.py".to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: lines,
        }],
    };
    let result = algorithms::left_flow::slice(&ctx, &diff, &config).unwrap();
    assert!(
        result.findings.is_empty(),
        "traversal-only algorithm minted a finding"
    );
}

fn assert_evidence_grade(
    algorithm: &str,
    evidence: &prism::finding_confidence::EvidencePath,
    expected: prism::finding_confidence::FindingConfidence,
) {
    use prism::finding_confidence::{classify_with_evidence, FindingTier, ParseQuality};
    let tier = if expected == prism::finding_confidence::FindingConfidence::Exact {
        FindingTier::Asserted
    } else {
        FindingTier::Candidate
    };
    assert_eq!(
        classify_with_evidence(algorithm, ParseQuality::Clean, evidence),
        (expected, tier)
    );
}

pub fn assert_finding_evidence_provenance_cases() {
    use prism::cpg::{FlowConfidence, FlowDoubt};
    use prism::finding_confidence::{EvidenceHop, FindingConfidence};
    // Python provenance binds a read to its reaching, unkilled definitions in scope (S1b).
    // Each case lists the (from, to) lines of the hops the evidence must hold.
    let cases: [(&str, usize, &[(usize, usize)], FindingConfidence); 3] = [
        ("def f():\n    query = request.GET['q']\n    cursor.execute(query)\n", 3, &[(2, 3)], FindingConfidence::Exact),
        // Writes in both arms of an `if`/`else`: the killed 6->11 edge is no origin. The arm
        // write `query = clean(query)` rebinds the name, so the origin is followed through
        // its right-hand read to line 6 (`clean` returns a constant, so neither the arm
        // line's spelling nor a return flow through `clean` can supply the hop 6->8).
        ("def clean(s):\n    return \"fixed\"\n\n\ndef f(c):\n    query = request.GET['q']\n    if c:\n        query = clean(query)\n    else:\n        query = clean(query)\n    cursor.execute(query)\n", 11, &[(6, 8), (8, 11)], FindingConfidence::Exact),
        // A capture read in a nested function: the enclosing owner's edge is cfg_incomplete.
        ("def f(request):\n    query = request.GET['q']\n\n    def g():\n        cursor.execute(query)\n", 5, &[(2, 5)], FindingConfidence::NameOnly),
    ];
    for (source, line, hops, expected) in cases {
        let files = evidence_parsed_files(&[("p.py", source)]);
        let result = evidence_run(
            &files,
            &evidence_diff("p.py", line),
            SlicingAlgorithm::ProvenanceSlice,
        );
        let evidence = evidence_at(&result, "untrusted_origin", "variable 'query'", Some(line));
        assert!(!evidence.hops.is_empty() && !evidence.crossed_unlabeled);
        assert_evidence_grade("provenance", evidence, expected);
        let expected_hop = match expected {
            FindingConfidence::Exact => FlowConfidence::Exact,
            FindingConfidence::NameOnly => FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete),
            _ => unreachable!(),
        };
        for &(from_line, to_line) in hops {
            assert!(
                evidence.hops.iter().any(|hop| matches!(hop,
                    EvidenceHop::DataFlow { from, to, confidence }
                        if from.line == from_line && to.line == to_line && *confidence == expected_hop)),
                "missing hop {from_line}->{to_line}: {evidence:?}"
            );
        }
    }

    // Another function's definition is no origin of `query` (S1b): the read's own line
    // (`~query`) classifies it, so the finding stays unlabeled with no related definition.
    let bridge = "def source():\n    query = request.GET['q']\n\ndef consume():\n    cursor.execute(query)\n";
    let files = evidence_parsed_files(&[("p.py", bridge)]);
    let result = evidence_run(
        &files,
        &evidence_diff("p.py", 5),
        SlicingAlgorithm::ProvenanceSlice,
    );
    let finding = result
        .findings
        .iter()
        .find(|finding| finding.description.contains("variable 'query'"))
        .expect("bridge finding");
    assert!(finding.related_lines.is_empty(), "{finding:?}");
    let evidence = evidence_at(&result, "untrusted_origin", "variable 'query'", Some(5));
    assert!(evidence.crossed_unlabeled && evidence.hops.is_empty());
    assert_evidence_grade("provenance", evidence, FindingConfidence::Unlabeled);
}

pub fn assert_finding_evidence_taint_cases() {
    use prism::cpg::{FlowConfidence, FlowDoubt};
    use prism::finding_confidence::{EvidenceHop, FindingConfidence};
    for (source, sink_line, expected) in [
        ("def f(request):\n    query = request.GET['q']\n    cursor.execute(query)\n", 3, FindingConfidence::Exact),
        ("def f(request, c):\n    query = request.GET['q']\n    if c:\n        query = clean(query)\n    else:\n        query = clean(query)\n    cursor.execute(query)\n", 7, FindingConfidence::NameOnly),
    ] {
        let files = evidence_parsed_files(&[("t.py", source)]);
        let result = evidence_run(&files, &evidence_diff("t.py", 2), SlicingAlgorithm::Taint);
        let evidence = evidence_at(&result, "taint_sink", "reaches sink", Some(sink_line));
        assert!(!evidence.hops.is_empty() && !evidence.crossed_unlabeled);
        assert_evidence_grade("taint", evidence, expected);
        let expected_hop = match expected {
            FindingConfidence::Exact => FlowConfidence::Exact,
            FindingConfidence::NameOnly => {
                FlowConfidence::NameOnly(FlowDoubt::Killed { kill_line: 4 })
            }
            _ => unreachable!(),
        };
        assert!(evidence.hops.iter().any(|hop| matches!(hop,
            EvidenceHop::DataFlow { from, to, confidence }
                if from.line == 2 && to.line == sink_line && *confidence == expected_hop)));
    }
}

pub fn assert_finding_evidence_taint_cross_file_case(killed: bool) {
    use prism::cpg::{FlowConfidence, FlowDoubt};
    use prism::finding_confidence::{EvidenceHop, FindingConfidence};
    let (source, expected) = if killed {
        (
            "def entry(request, c):\n    query = request.GET['q']\n    if c:\n        query = clean(query)\n    else:\n        query = clean(query)\n    deliver(query)\nfrom b import deliver\n",
            FindingConfidence::NameOnly,
        )
    } else {
        (
            "def entry(request):\n    query = request.GET['q']\n    deliver(query)\nfrom b import deliver\n",
            FindingConfidence::Exact,
        )
    };
    let callee = "def deliver(query):\n    marker = 0\n    cursor.execute(query)\n";
    let sink_line = 3;
    let files = evidence_parsed_files(&[("a.py", source), ("b.py", callee)]);
    let result = evidence_run(&files, &evidence_diff("a.py", 2), SlicingAlgorithm::Taint);
    let evidence = evidence_at_file(&result, "b.py", "taint_sink", "reaches sink", sink_line);
    assert!(
        !evidence.hops.is_empty() && !evidence.crossed_unlabeled,
        "cross-file sink must retain its accepted witness: {evidence:#?}"
    );
    assert_evidence_grade("taint", evidence, expected);
    assert!(
        evidence.hops.iter().any(|hop| matches!(hop,
            EvidenceHop::DataFlow { from, to, .. }
                if from.file == "a.py" && to.file == "b.py")),
        "selected witness must contain the cross-file delivery hop: {evidence:#?}"
    );
    assert!(
        evidence.hops.iter().any(|hop| matches!(hop,
        EvidenceHop::DataFlow { from, to, confidence }
            if from.file == "b.py"
                && to.file == "b.py"
                && to.line == sink_line
                && *confidence == FlowConfidence::Exact)),
        "selected witness must retain the Exact sink hop: {evidence:#?}"
    );
    if killed {
        assert!(
            evidence.hops.iter().any(|hop| matches!(hop,
            EvidenceHop::DataFlow { from, to, confidence }
                if from.file == "a.py"
                    && from.line == 2
                    && to.file == "a.py"
                    && to.line == 7
                    && *confidence
                        == FlowConfidence::NameOnly(FlowDoubt::Killed { kill_line: 4 }))),
            "selected witness must retain the NameOnly pre-call hop: {evidence:#?}"
        );
    }
}

fn call_evidence_fixture(name_only: bool) -> (BTreeMap<String, ParsedFile>, DiffInput) {
    if name_only {
        let sources = [
            (
                "src/api.c",
                "\n#include <stdlib.h>\n\nint process(int *data, int len) {\n    for (int i = 0; i < len; i++) {\n        data[i] *= 2;\n    }\n    return 0;\n}\n",
            ),
            (
                "src/driver.c",
                "\n#include \"api.h\"\n\nstruct operations {\n    int (*process)(int *data, int len);\n};\n\nint run_pipeline(struct operations *ops, int *data, int len) {\n    int ret = ops->process(data, len);\n    consume(ret);\n    return ret;\n}\n",
            ),
        ];
        (
            evidence_parsed_files(&sources),
            evidence_diff("src/api.c", 8),
        )
    } else {
        let sources = [
            (
                "src/device.c",
                "\nint open_device(const char *path) {\n    int fd = open(path, 0);\n    return fd;\n}\n",
            ),
            (
                "src/init.c",
                "\nvoid init_system(void) {\n    int fd = open_device(\"/dev/eth0\");\n    use_fd(fd);\n}\n",
            ),
        ];
        (
            evidence_parsed_files(&sources),
            evidence_diff("src/device.c", 4),
        )
    }
}

pub fn assert_finding_evidence_call_cases(algorithm: SlicingAlgorithm, name: &str) {
    use prism::finding_confidence::{EvidenceHop, FindingConfidence};
    use prism::resolution::ResolutionConfidence;
    for (name_only, expected) in [
        (false, FindingConfidence::Exact),
        (true, FindingConfidence::NameOnly),
    ] {
        let (files, diff) = call_evidence_fixture(name_only);
        let result = evidence_run(&files, &diff, algorithm);
        let category = if name == "echo" {
            "missing_error_handling"
        } else {
            "unprotected_caller"
        };
        let changed_name = if name_only { "process" } else { "open_device" };
        let evidence = evidence_at(&result, category, changed_name, None);
        assert!(!evidence.hops.is_empty() && !evidence.crossed_unlabeled);
        assert_evidence_grade(name, evidence, expected);
        let expected_call = if name_only {
            ResolutionConfidence::NameOnly
        } else {
            ResolutionConfidence::Exact
        };
        let expected_line = if name_only { 9 } else { 3 };
        assert!(evidence.hops.iter().any(|hop| matches!(hop,
            EvidenceHop::Call { edge, confidence }
                if edge.call_site_line == expected_line
                    && edge.confidence == expected_call
                    && *confidence == expected_call)));
    }
}
