// Base-compatible observer: compile identical bytes against each library; no production overlay.
use prism::{repo_loader, navigation::{NavigationIndex,queries}};
use serde_json::json;
fn main() {
    let args: Vec<_> = std::env::args().collect();
    prism::build_pool::install(|| {
        let repo = repo_loader::load_repo(std::path::Path::new(&args[1])).unwrap();
        let spans: Vec<_> = repo.files.iter().flat_map(|(f,p)| p.all_functions().into_iter().map(move |n| {
            let (a,b) = p.node_line_range(&n);
            json!([f,n.start_byte(),n.end_byte(),p.assignment_lvalue_spans_on_lines(&n,&(a..=b).collect()).iter().map(|s|
                json!([s.line,s.start_byte,s.end_byte,&s.path])).collect::<Vec<_>>()])
        })).collect();
        let index = NavigationIndex::build(&repo);
        println!("{}",json!({"spans":spans,"edges":queries::dfg_edge_dump(index.cpg()),
            "call_stats":queries::call_stats(index.call_graph())}));
    });
}
