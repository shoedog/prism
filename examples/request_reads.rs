//! Reader for the request-reads producer (lane 6 port, Refs #845); not a published surface.
//!
//! `request_reads <repo> [--out FILE]` loads the shared inventory of `<repo>` (every Python file
//! parsed once, every skip record of the walk) and writes JSONL: a `meta` row, one
//! `inventory_file` row per loaded file, one `inventory_skip` row per skip record, the module
//! census of every loaded file (`census_module`, `census_name`) and a terminal `summary`. Paths
//! are repository-relative; the output carries no path of the repository root.
use anyhow::{bail, Context, Result};
use prism::framework_entries::request_reads::rows::census_rows;
use prism::framework_entries::request_reads::Inventory;
use serde::Serialize;
use std::io::Write;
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
    census_names: usize,
    files: usize,
    kind: &'static str,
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
    line(
        out,
        &Summary {
            census_names,
            files: inventory.files().len(),
            kind: "summary",
            skipped: inventory.skipped().len(),
            syntax_errors,
        },
    )
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (repo, out) = match args.as_slice() {
        [repo] => (repo, None),
        [repo, flag, out] if flag == "--out" => (repo, Some(out)),
        _ => bail!("usage: request_reads <repo> [--out FILE]"),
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
