//! Complete DataFlow endpoints (including ReturnValue) and the separate exact-call seam.
use super::*;
use petgraph::visit::EdgeRef;
use prism::cpg::{CpgEdge, CpgNode};
#[cfg(test)]
#[path = "owner_binding_tests.rs"]
mod owner_binding_tests;
#[cfg(test)]
#[path = "foreign_scope_tests.rs"]
mod foreign_scope_tests;

// Exactly file.rs::file_refs_impl's pass enumeration and name-admission gate.
// Keep BOTH template passes in inventories: the producer really iterates both.
pub fn producer_owners(p: &ParsedFile) -> Vec<Node<'_>> {
    p.all_functions().into_iter().filter(|n|p.dfg_owner_name(n).is_some()).collect()
}

fn endpoint_owner(candidates: &[(usize,usize,usize)], bytes: (usize,usize)) -> usize {
    if candidates.len()==1 {return candidates[0].0;}
    let found: Vec<_>=candidates.iter().filter(|(_,a,b)|
        bytes.0<bytes.1 && *a<=bytes.0 && bytes.1<=*b).collect();
    assert_eq!(found.len(),1,"ambiguous graph owner binding: {bytes:?}");found[0].0
}

pub fn exact(p: &ParsedFile) -> Vec<Value> {
    let mut stack=vec![p.tree.root_node()]; let mut rows=vec![];
    while let Some(n)=stack.pop() {
        stack.extend(n.named_children(&mut n.walk()));
        if !p.language.is_call_node(n.kind()) { continue; }
        let lhs=p.assignment_for_exact_call(n.start_byte(),n.end_byte()).map(|a| json!({
            "parent":[a.start_byte,a.end_byte],"rhs":[a.rhs_start_byte,a.rhs_end_byte],
            "lhs":a.lvalues.iter().map(|s|json!([s.line,s.start_byte,s.end_byte,s.path])).collect::<Vec<_>>()}));
        rows.push(json!([p.path,n.start_byte(),n.end_byte(),lhs]));
    }
    rows.sort_by_cached_key(Value::to_string);rows
}
pub fn flows(index: &NavigationIndex, files: &BTreeMap<String,ParsedFile>, records: &[Value], out: &Path, limit: Option<usize>) {
    scoped_flows(index,files,records,out,limit,&[]);
}

// Empty family retains forced/fixture observation semantics. For native scoped
// runs, classify raw endpoints BEFORE binding any owner, including zero-width ones.
pub fn scoped_flows(index: &NavigationIndex, files: &BTreeMap<String,ParsedFile>, records: &[Value], out: &Path, limit: Option<usize>, family: &[Language]) {
    let target=|file: &str| family.is_empty() || family.contains(&files[file].language);
    let mut counts=BTreeMap::from([("dataflow",[0usize;3]),("calls",[0usize;3]),("cpg_calls",[0usize;3])]);
    let mut refused=std::io::BufWriter::new(fs::File::create(out.join("scope-edges.jsonl")).unwrap());
    let mut classify=|kind: &str, from: &str, to: &str| {
        let (f,t)=(target(from),target(to));
        let slot=if f && t {0} else if !f && !t {1} else {2};
        counts.get_mut(kind).unwrap()[slot]+=1;
        slot==2
    };
    // Audit both call directions, even when no DataFlow edge was constructed.
    let cg=index.call_graph();
    if !family.is_empty() { for site in cg.calls.values().flatten() {
        for resolved in cg.resolve_call_site_full(site).resolved {
            if classify("calls",&site.caller.file,&resolved.target.file) {
                writeln!(refused,"{}",json!({"kind":"calls","from_file":site.caller.file,
                    "to_file":resolved.target.file,"site":site,"target":resolved.target,
                    "confidence":resolved.confidence,"resolution_kind":resolved.kind})).unwrap();
            }
        }
    }}
    let cpg=index.cpg();
    // Complete audit even in a bounded timing export; no early break can hide a
    // cross-family edge. No foreign endpoint is passed to endpoint_owner.
    if !family.is_empty() { for e in cpg.graph.edge_references() {
        let kind=match e.weight() {CpgEdge::DataFlow(_)=>"dataflow",CpgEdge::Call(_)=>"cpg_calls",_=>continue};
        let f=&cpg.graph[e.source()];let t=&cpg.graph[e.target()];
        if classify(kind,f.file(),t.file()) {
            writeln!(refused,"{}",json!({"kind":kind,"from_file":f.file(),"to_file":t.file(),
                "from_node":f,"to_node":t,"label":e.weight()})).unwrap();
        }
    }}
    drop(classify);
    refused.flush().unwrap();
    if !family.is_empty() {
        let count=|k| {let n=counts[k];json!({"target":n[0],"foreign_only":n[1],"cross_family":n[2]})};
        write(out,"observer-scope.json",&json!({"schema":1,"family":family,
            "target_files":files.keys().filter(|p|target(p)).count(),
            "foreign_files":files.keys().filter(|p|!target(p)).count(),
            "dataflow":count("dataflow"),"calls":count("calls"),"cpg_calls":count("cpg_calls")}));
        assert!(counts.values().all(|n|n[2]==0),"identity failure: cross-family edge; see scope-edges.jsonl");
    }
    // Bind producer passes once. Roots never alias callable geometry.
    let by_path: BTreeMap<_,_>=records.iter().map(|r|(r["path"].as_str().unwrap(),r)).collect();
    let mut bindings: BTreeMap<(String,String,usize),Vec<(usize,usize,usize)>>=BTreeMap::new();
    let mut table=std::io::BufWriter::new(fs::File::create(out.join("owner-table.jsonl")).unwrap());
    let mut next_id=0;
    for (file,p) in files {
        if !target(file) {continue;}
        let record=by_path[file.as_str()];let mut geometry=BTreeMap::new();
        for o in record["owners"].as_array().unwrap() {
            let mut key=json!({});
            for field in ["lane","path","sha256","language","grammar","config","census_scope","census_digest"] { key[field]=record[field].clone(); }
            key["owner"]=o["owner"].clone();
            writeln!(table,"{}",json!({"id":next_id,"key":key})).unwrap();
            if o["root"]==false {
                let k=(o["owner"][0].as_str().unwrap().to_owned(),o["owner"][1].as_u64().unwrap() as usize,o["owner"][2].as_u64().unwrap() as usize);
                assert!(geometry.insert(k,next_id).is_none(),"duplicate callable geometry");
            }
            next_id+=1;
        }
        for n in producer_owners(p) {
            if let Some(name)=p.dfg_owner_name(&n) {
                // F6's wrapper/direct-inner pair shares one graph identity when on the
                // same line. Its two pass inventories remain independently addressable.
                // No other nested/local callable is collapsed, nor multiline templates.
                if p.language==Language::Cpp && n.kind()=="function_definition" && n.parent().is_some_and(|outer|
                    outer.kind()=="template_declaration" && outer.start_position().row==n.start_position().row &&
                    p.dfg_owner_name(&outer).as_ref()==Some(&name)) {continue;}
                let id=geometry[&(n.kind().to_owned(),n.start_byte(),n.end_byte())];
                bindings.entry((file.clone(),name,n.start_position().row+1)).or_default().push((id,n.start_byte(),n.end_byte()));
            }
        }
    }
    let owner=|node: &CpgNode| {
        let (file,name,line,bytes)=match node {
            CpgNode::Variable{file,function,function_start_line,start_byte,end_byte,..}|CpgNode::ReturnValue{file,function,function_start_line,start_byte,end_byte,..} => (file,function,*function_start_line,(*start_byte,*end_byte)),
            _=>panic!("DataFlow endpoint without owner"),
        };
        let found=&bindings[&(file.clone(),name.clone(),line)];
        endpoint_owner(found,bytes)
    };
    let mut rows=vec![];
    for e in cpg.graph.edge_references() {
        if let CpgEdge::DataFlow(label)=e.weight() {
            if limit.is_some_and(|n| rows.len()>=n) { break; }
            let f=&cpg.graph[e.source()];let t=&cpg.graph[e.target()];
            if !target(f.file()) || !target(t.file()) {continue;}
            rows.push(json!({"owners":[owner(f),owner(t)],"from_node":f,"to_node":t,"label":label}).to_string());
        }
    }
    // Serialize once, then sort compact strings instead of repeatedly serializing trees.
    rows.sort_unstable();
    let mut output=std::io::BufWriter::new(fs::File::create(out.join("flow.jsonl")).unwrap());
    for r in rows {writeln!(output,"{r}").unwrap();}
}

#[test]
fn xread_exact_call_parity() {
    for (language,source) in [(Language::C,"int f(){int a=first();return wrap(second());}"),
        (Language::Cpp,"int f(){int a=first();return wrap(second());}"),
        (Language::Java,"class T { void f(){ int a=first(), b=second(); } }")] {
        let p=ParsedFile::parse("calls",source,language).unwrap();let rows=exact(&p);
        let first=source.find("first()").unwrap();let second=source.find("second()").unwrap();
        assert!(rows.iter().any(|r|r[1]==first && !r[3].is_null()));
        assert!(rows.iter().any(|r|r[1]==second && r[3].is_null()));
        assert_eq!(rows,exact(&p));
    }
}


#[test]
fn xread_flow_owner_interning() {
    prism::build_pool::install(|| {
        let root=std::env::temp_dir().join(format!("xread-flow-{}",std::process::id()));
        fs::create_dir(&root).unwrap();
        let source="int twice(int x){ int y=x; return y; }\nint run(){int z=twice(2);return z;}";
        let p=ParsedFile::parse("calls.c",source,Language::C).unwrap();
        let records=vec![json!({"lane":"fixture","path":"calls.c","sha256":hash(source.as_bytes()),"language":"C","grammar":"g","config":"c","census_scope":"test","census_digest":[],"owners":inventory(&p,&CMacroCensus::from_files(&BTreeMap::new()))})];
        let repo=repo_loader::xread_forced_repo(&root,BTreeMap::from([("calls.c".to_owned(),p)]));
        let index=NavigationIndex::build(&repo).with_modified_cpg_for_testing(|cpg| {
            use prism::{access_path::AccessPath,cpg::{FlowConfidence,VarAccess}};
            // Exercise the observer independently of product DFG admission for this fixture.
            cpg.graph.retain_edges(|g,e| !matches!(g[e],CpgEdge::DataFlow(_)));
            let variable=|name: &str,start,access| CpgNode::Variable {
                path:AccessPath::simple(name),file:"calls.c".into(),function:"twice".into(),
                function_start_line:1,line:1,access,start_byte:start,end_byte:start+1,
            };
            let x=cpg.graph.add_node(variable("x",source.find("x)").unwrap(),VarAccess::Def));
            let y=cpg.graph.add_node(variable("y",source.find("return y").unwrap()+7,VarAccess::Use));
            let ret=source.rfind("return z").unwrap();
            let returned=cpg.graph.add_node(CpgNode::ReturnValue {
                file:"calls.c".into(),function:"run".into(),function_start_line:2,line:2,
                return_start_byte:ret,return_end_byte:ret+9,child_slot:0,start_byte:ret+7,end_byte:ret+8,
            });
            cpg.graph.add_edge(x,y,CpgEdge::DataFlow(FlowConfidence::Exact));
            cpg.graph.add_edge(x,y,CpgEdge::DataFlow(FlowConfidence::Exact));
            cpg.graph.add_edge(y,returned,CpgEdge::DataFlow(FlowConfidence::Exact));
        });
        flows(&index,&repo.files,&records,&root,None);
        let table: Vec<Value>=fs::read_to_string(root.join("owner-table.jsonl")).unwrap().lines().map(|s|serde_json::from_str(s).unwrap()).collect();
        let observed: Vec<Value>=fs::read_to_string(root.join("flow.jsonl")).unwrap().lines().map(|s|serde_json::from_str(s).unwrap()).collect();
        assert_eq!(observed.len(),3);
        assert_eq!(observed.iter().filter(|r|r["owners"][0]!=r["owners"][1]).count(),1);
        let mut expanded=vec![];
        for mut row in observed {
            for endpoint in row["owners"].as_array_mut().unwrap() { *endpoint=table[endpoint.as_u64().unwrap() as usize]["key"].clone(); }
            expanded.push(row.to_string());
        }
        // Independent old binding algorithm: all endpoint identities and duplicates survive.
        let owner=|node: &CpgNode| {
            let (name,line)=match node { CpgNode::Variable{function,function_start_line,..}|CpgNode::ReturnValue{function,function_start_line,..}=>(function,*function_start_line),_=>panic!("endpoint") };
            let p=&repo.files["calls.c"];
            let matches: Vec<_>=p.all_functions().into_iter().filter(|n|n.start_position().row+1==line && p.dfg_owner_name(n).as_ref()==Some(name)).collect();
            assert_eq!(matches.len(),1);let n=matches[0];
            table.iter().find(|r|r["key"]["owner"][1]==n.start_byte() && r["key"]["owner"][2]==n.end_byte()).unwrap()["key"].clone()
        };
        let cpg=index.cpg();let mut expected=vec![];
        for e in cpg.graph.edge_references() { if let CpgEdge::DataFlow(label)=e.weight() {
            let f=&cpg.graph[e.source()];let t=&cpg.graph[e.target()];
            expected.push(json!({"owners":[owner(f),owner(t)],"from_node":f,"to_node":t,"label":label}).to_string());
        }}
        expanded.sort();expected.sort();assert!(!expected.is_empty());assert_eq!(expanded,expected);
        assert_eq!(expanded.windows(2).filter(|pair|pair[0]==pair[1]).count(),1);
        flows(&index,&repo.files,&records,&root,Some(0));
        assert_eq!(fs::metadata(root.join("flow.jsonl")).unwrap().len(),0);
        fs::remove_dir_all(root).unwrap();
    });
}
