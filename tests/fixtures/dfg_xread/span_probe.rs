use prism::ast::ParsedFile;
use prism::languages::Language;
use std::{env, fs, collections::BTreeSet};
fn main() {
 let path=env::args().nth(1).unwrap(); let src=fs::read_to_string(&path).unwrap();
 let language=if path.ends_with(".cpp") {Language::Cpp} else if path.ends_with(".java") {Language::Java} else {Language::C};
 let parsed=ParsedFile::parse(&path,&src,language).unwrap();
 let lines:BTreeSet<usize>=(1..=src.lines().count()).collect();
 for function in parsed.all_functions(){ for span in parsed.assignment_lvalue_spans_on_lines(&function,&lines) { println!("{}\t{}\t{}\t{:?}\t{:?}",span.line,span.start_byte,span.end_byte,span.path.to_string(),&src[span.start_byte..span.end_byte]); } }
}
