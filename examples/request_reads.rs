//! Reader for the request-reads producer (lane 6 port, Refs #845); not a published surface.
//!
//! `request_reads <repo> [--out FILE]` loads the shared inventory of `<repo>` (every Python file
//! parsed once, every skip record of the walk) and writes JSONL: a `meta` row, one
//! `inventory_file` row per loaded file, one `inventory_skip` row per skip record, the module
//! census of every loaded file (`census_module`, `census_name`), one `registration` row per
//! certified registration (admitted or not, with its admission, its option-ruling flag and its
//! `formals_classified` flag: a consumer reads only rows where it is true), one `read` row per
//! read of a builtin-scalar path or query parameter in a certified handler (S2: whole value, by
//! byte span, at an admitted registration) and a terminal `summary`, whose `formals_classified`
//! counts the registration rows per flag value and whose `flagged_by_option_ruling` counts the
//! admitted rows the option ruling flags, by keyword. The same count is printed to stderr on every run, as one line
//! `request_reads: option_ruling: flagged N admitted registrations[: keyword=count ...]`. Paths
//! are repository-relative; the output carries no path of the repository root.
//!
//! `request_reads --resolve QUERIES` is a test-only entry for the resolution oracle: `QUERIES` is
//! JSONL of `{"repo", "module", "level", "importing"}` with an optional `root` (a source root's
//! repository path, chosen by the caller: an absolute module is then looked up below it), and each
//! line gets one JSONL answer of `Inventory::resolve` (`source:<path>`, `namespace:<path>`,
//! `absent` or `withheld:<why>`), the inventory loaded once per run of consecutive queries on the
//! same repository.
use anyhow::{bail, Context, Result};
use prism::framework_entries::request_reads::read_rows::read_row;
use prism::framework_entries::request_reads::rows::{
    census_rows, flagged_by_keyword, flagged_line, registration_row,
};
use prism::framework_entries::request_reads::{
    reads, registrations, Admission, Inventory, ModuleLookup,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::path::Path;

const SCHEMA: &str = "request_reads/1";

#[derive(Serialize)]
struct Meta {
    kind: &'static str,
    schema: &'static str,
}

#[derive(Serialize)]
struct FileRow<'a> {
    kind: &'static str,
    path: &'a str,
}

#[derive(Serialize)]
struct SkipRow<'a> {
    kind: &'static str,
    path: &'a str,
    reason: &'a prism::repo_loader::SkipReason,
    selected: bool,
}

#[derive(Serialize)]
struct Summary {
    admitted: usize,
    census_names: usize,
    files: usize,
    flagged_by_option_ruling: BTreeMap<String, usize>,
    /// Registration rows by their `formals_classified` flag (`"true"`, `"false"`).
    formals_classified: BTreeMap<&'static str, usize>,
    kind: &'static str,
    reads: usize,
    registrations: usize,
    skipped: usize,
    syntax_errors: usize,
}

fn line(out: &mut impl Write, row: &impl Serialize) -> Result<()> {
    serde_json::to_writer(&mut *out, row)?;
    out.write_all(b"\n")?;
    Ok(())
}

fn write_rows(inventory: &Inventory, out: &mut impl Write) -> Result<()> {
    line(
        out,
        &Meta {
            kind: "meta",
            schema: SCHEMA,
        },
    )?;
    for path in inventory.files().keys() {
        line(
            out,
            &FileRow {
                kind: "inventory_file",
                path,
            },
        )?;
    }
    for skip in inventory.skipped() {
        line(
            out,
            &SkipRow {
                kind: "inventory_skip",
                path: &skip.path,
                reason: &skip.reason,
                selected: skip.selected,
            },
        )?;
    }
    let (mut census_names, mut syntax_errors) = (0, 0);
    for (path, file) in inventory.files() {
        let (module, names) = census_rows(path, file);
        syntax_errors += usize::from(module.syntax_error);
        census_names += names.len();
        line(out, &module)?;
        for name in &names {
            line(out, name)?;
        }
    }
    let registrations = registrations(inventory).map_err(|error| anyhow::anyhow!("{error}"))?;
    let count = |admission| {
        (registrations.iter())
            .filter(|r| r.admission == admission)
            .count()
    };
    for registration in &registrations {
        line(out, &registration_row(registration))?;
    }
    let reads = reads(inventory, &registrations);
    for read in &reads {
        line(out, &read_row(read))?;
    }
    let mut classified = BTreeMap::from([("false", 0), ("true", 0)]);
    for registration in &registrations {
        let value = if registration.formals_classified {
            "true"
        } else {
            "false"
        };
        *classified.entry(value).or_default() += 1;
    }
    let flagged = flagged_by_keyword(&registrations);
    eprintln!("request_reads: {}", flagged_line(&flagged));
    line(
        out,
        &Summary {
            admitted: count(Admission::Admitted),
            census_names,
            files: inventory.files().len(),
            flagged_by_option_ruling: flagged,
            formals_classified: classified,
            kind: "summary",
            reads: reads.len(),
            registrations: registrations.len(),
            skipped: inventory.skipped().len(),
            syntax_errors,
        },
    )
}

#[derive(Deserialize)]
struct Query {
    repo: String,
    module: String,
    level: usize,
    importing: String,
    #[serde(default)]
    root: String,
}

fn answer(lookup: ModuleLookup) -> String {
    match lookup {
        ModuleLookup::Source(path) => format!("source:{path}"),
        ModuleLookup::Namespace(path) => format!("namespace:{path}"),
        ModuleLookup::Absent => "absent".to_owned(),
        ModuleLookup::Unavailable(why) => format!("withheld:{why:?}"),
    }
}

fn resolve_queries(queries: &str) -> Result<()> {
    let input = std::fs::File::open(queries).with_context(|| format!("opening {queries}"))?;
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    let mut loaded: Option<(String, Inventory)> = None;
    for text in std::io::BufReader::new(input).lines() {
        let query: Query = serde_json::from_str(&text?)?;
        if loaded.as_ref().is_none_or(|(repo, _)| *repo != query.repo) {
            let inventory = Inventory::load(Path::new(&query.repo)).context("loading")?;
            loaded = Some((query.repo.clone(), inventory));
        }
        let (_, inventory) = loaded.as_ref().expect("loaded above");
        let module = match (query.root.as_str(), query.level) {
            ("", _) | (_, 1..) => query.module,
            (root, 0) => format!("{}.{}", root.replace('/', "."), query.module),
        };
        let lookup = inventory.resolve(&module, query.level, &query.importing);
        line(&mut out, &answer(lookup))?;
    }
    out.flush()?;
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (repo, out) = match args.as_slice() {
        [flag, queries] if flag == "--resolve" => return resolve_queries(queries),
        [repo] => (repo, None),
        [repo, flag, out] if flag == "--out" => (repo, Some(out)),
        _ => bail!("usage: request_reads <repo> [--out FILE] | --resolve QUERIES"),
    };
    let inventory = Inventory::load(Path::new(repo)).context("loading the inventory")?;
    match out {
        Some(out) => {
            let file = std::fs::File::create(out).with_context(|| format!("creating {out}"))?;
            let mut writer = std::io::BufWriter::new(file);
            write_rows(&inventory, &mut writer)?;
            writer.flush()?;
        }
        None => write_rows(&inventory, &mut std::io::stdout().lock())?,
    }
    Ok(())
}
