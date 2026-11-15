use prism::ast::ParsedFile;
use prism::languages::Language;
use std::{env, fs, collections::BTreeSet};
// `--root FILE` prints the spans of the root node (the whole file, file-scope initialisers included); the default is the union over
// the file's functions. `--owners FILE` prints fixture hygiene facts (contract section 10, G27) as TSV: one `owner` line per function
// (`owner<TAB>start_line<TAB>end_line<TAB>error_nodes<TAB>statements`) and one `stmt` line per statement-like node
// (`stmt<TAB>start_line<TAB>start_byte<TAB>end_byte`). Statement-like: any `*_statement` node except a compound block,
// plus C/C++ `declaration` and Java `local_variable_declaration`.
fn is_stmt(kind:&str)->bool{ (kind.ends_with("_statement") && kind!="compound_statement") || kind=="declaration" || kind=="local_variable_declaration" }
fn owners(path:&str,src:&str,language:Language){
 let parsed=ParsedFile::parse(path,src,language).unwrap();
 for function in parsed.all_functions(){
  let (mut errors,mut stmts)=(0,0);
  let mut cursor=function.walk(); let mut done=false;
  while !done {
   let n=cursor.node();
   if n.is_error()||n.is_missing(){errors+=1;} if is_stmt(n.kind()){stmts+=1;}
   if cursor.goto_first_child(){continue;}
   loop { if cursor.goto_next_sibling(){break;} if cursor.node().id()==function.id() || !cursor.goto_parent(){done=true;break;} if cursor.node().id()==function.id(){done=true;break;} }
  }
  println!("owner\t{}\t{}\t{}\t{}",function.start_position().row+1,function.end_position().row+1,errors,stmts);
 }
 let mut cursor=parsed.tree.walk(); let mut done=false;
 while !done {
  let n=cursor.node();
  if is_stmt(n.kind()){ println!("stmt\t{}\t{}\t{}",n.start_position().row+1,n.start_byte(),n.end_byte()); }
  if cursor.goto_first_child(){continue;}
  loop { if cursor.goto_next_sibling(){break;} if !cursor.goto_parent(){done=true;break;} }
 }
}
fn main() {
 let mut args:Vec<String>=env::args().collect();
 let owners_mode=args.get(1).map(|a|a=="--owners").unwrap_or(false);
 if owners_mode { args.remove(1); }
 let root_mode=args.get(1).map(|a|a=="--root").unwrap_or(false);
 if root_mode { args.remove(1); }
 let path=args[1].clone(); let src=fs::read_to_string(&path).unwrap();
 let language=if path.ends_with(".cpp") {Language::Cpp} else if path.ends_with(".java") {Language::Java} else {Language::C};
 if owners_mode { owners(&path,&src,language); return; }
 let parsed=ParsedFile::parse(&path,&src,language).unwrap();
 let lines:BTreeSet<usize>=(1..=src.lines().count()).collect();
 if root_mode { // `--root`: the spans of the whole file (file-scope initialisers included), one query over the root node
  for span in parsed.assignment_lvalue_spans_on_lines(&parsed.tree.root_node(),&lines) { println!("{}\t{}\t{}\t{:?}\t{:?}",span.line,span.start_byte,span.end_byte,span.path.to_string(),&src[span.start_byte..span.end_byte]); }
  return;
 }
 for function in parsed.all_functions(){ for span in parsed.assignment_lvalue_spans_on_lines(&function,&lines) { println!("{}\t{}\t{}\t{:?}\t{:?}",span.line,span.start_byte,span.end_byte,span.path.to_string(),&src[span.start_byte..span.end_byte]); } }
}
