use prism::{ast::ParsedFile, languages::Language};

#[test]
fn xread_exact_call_parity() {
    for language in [Language::C, Language::Cpp, Language::Java] {
        let body = "int a=first(), b=second(); return wrap(nested());";
        let source = if language == Language::Java {
            format!("class T {{ int f(){{ {body} }} }}")
        } else {
            format!("int f(){{ {body} }}")
        };
        let p = ParsedFile::parse("calls", &source, language).unwrap();
        let at = source.find("first()").unwrap();
        let info = p.assignment_for_exact_call(at, at + 7).unwrap();
        let parent = if language == Language::Java {
            "int a=first(), b=second();"
        } else {
            "a=first()"
        };
        assert_eq!(&source[info.start_byte..info.end_byte], parent);
        assert_eq!((info.rhs_start_byte, info.rhs_end_byte), (at, at + 7));
        let lhs = source.find("a=").unwrap();
        assert_eq!(info.lvalues.len(), 1);
        assert_eq!(
            (
                info.lvalues[0].start_byte,
                info.lvalues[0].end_byte,
                info.lvalues[0].path.to_string()
            ),
            (lhs, lhs + 1, "a".into())
        );
        let second = source.find("second()").unwrap();
        let later = p.assignment_for_exact_call(second, second + 8);
        if language == Language::Java {
            assert_eq!(later, None);
        } else {
            assert_eq!(later.unwrap().lvalues[0].path.to_string(), "b");
        }
        let nested = source.find("nested()").unwrap();
        assert_eq!(p.assignment_for_exact_call(nested, nested + 8), None);
        assert_eq!(p.assignment_for_exact_call(at + 1, at + 7), None);
    }
}
