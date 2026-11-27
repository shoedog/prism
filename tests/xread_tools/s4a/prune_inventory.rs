// Included inside each matrix module, so inline cases, native header parsing and owner
// selection are identical to the actual prune gate. Always write the entire population.
#[test]
#[ignore = "controller-only per-key inventory on both products"]
fn xread_s4a_prune_inventory() {
    use std::io::Write;
    let suite = if module_path!().ends_with("::c_prune_tests") {
        "c"
    } else {
        "cpp"
    };
    let dest = PathBuf::from(std::env::var_os("PRISM_XREAD_S4A_PRUNE").unwrap());
    let mut out = std::io::BufWriter::new(
        std::fs::File::create_new(dest.join(format!("{suite}.jsonl"))).unwrap(),
    );
    let obligations = rows();
    let mut seen = 0;
    for (name, file, source) in matrix_inputs() {
        let lang = if file.ends_with(".h") || file.ends_with(".c") {
            Language::C
        } else {
            Language::Cpp
        };
        let parsed = ParsedFile::parse(&file, &source, lang).unwrap();
        let base = Producer::file_refs_frozen(&file, &parsed);
        let active =
            super::alias_occurrence::without_policy(|| Producer::file_refs(&file, &parsed));
        let (b, a) = (owner_pairs(&base), owner_pairs(&active));
        for row in obligations.iter().filter(|r| r["case"] == name.as_str()) {
            let key = (
                row["path"].as_str().unwrap().to_owned(),
                row["def_line"].as_u64().unwrap() as usize,
                row["use_line"].as_u64().unwrap() as usize,
            );
            let owner = |f: &str| row.get("owner").is_none_or(|o| o == f);
            let only = |s: Option<&Owners>| {
                s.into_iter()
                    .flatten()
                    .filter(|(f, _)| owner(f))
                    .cloned()
                    .collect::<Owners>()
            };
            let geometry = |refs: &super::FileRefs| {
                let locations = |ds: &std::collections::BTreeMap<_, _>, line| {
                    let mut found = Vec::new();
                    for loc in ds.values().flatten() {
                        let loc: &crate::data_flow::VarLocation = loc;
                        if loc.line == line && loc.path.to_string() == key.0 && owner(&loc.function)
                        {
                            found.push((
                                &loc.function,
                                loc.function_start_line,
                                loc.start_byte,
                                loc.end_byte,
                            ));
                        }
                    }
                    found.sort();
                    serde_json::json!(found)
                };
                serde_json::json!({"defs":locations(&refs.defs,key.1),"uses":locations(&refs.uses,key.2)})
            };
            writeln!(out,"{}",serde_json::json!({"row":row, "before_prune":only(b.get(&key)),
                "after_prune":only(a.get(&key)), "frozen":geometry(&base), "active":geometry(&active)})).unwrap();
            seen += 1;
        }
    }
    out.flush().unwrap();
    assert_eq!(seen, obligations.len());
}
