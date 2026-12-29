//! A macro between `class` and the name (#529): what is blanked, and what the class then has.

use super::without_class_macros;
use crate::ast::ParsedFile;
use crate::languages::Language;
use crate::type_db::TypeDatabase;
use std::collections::BTreeMap;

/// The functions of a file with their owners.
fn functions(file: &ParsedFile) -> Vec<String> {
    let text = |node: tree_sitter::Node<'_>| file.node_text(&node).to_string();
    let function = |node: &tree_sitter::Node<'_>| {
        let name = file.language.function_name(node).map(text);
        let owner = file.language.method_owner(node).map(text);
        format!(
            "{}::{}",
            owner.unwrap_or_default(),
            name.unwrap_or_default()
        )
    };
    file.all_functions().iter().map(function).collect()
}

const OPTIONS: &str = "struct API_EXPORT Options {\n  Options();\n  int size;\n};\n";
const STATUS: &str =
    "class API_EXPORT Status final : public Base {\n public:\n  Status() : code_(0) {}\n  \
    bool ok() const { return code_ == 0; }\n private:\n  int code_;\n};\n";

#[test]
fn the_macro_before_a_class_name_is_blanked() {
    use Language::{Cpp, C};
    // The part of the text that the parser does not get.
    let blanked = [
        (Cpp, OPTIONS, "API_EXPORT"),
        (C, OPTIONS, "API_EXPORT"),
        (Cpp, STATUS, "API_EXPORT"),
        (Cpp, "class LOCKABLE API Mutex { ~Mutex(); };", "LOCKABLE API"),
        (Cpp, "class CAPABILITY(m) Mutex { Mutex() {} };", "CAPABILITY(m)"),
        (Cpp, "class API\n  Mutex\n{ Mutex(); };", "API"),
        (Cpp, "class API ns::Mutex { Mutex(); };", ""),
        (Cpp, "template <> struct API Hash<int> { Hash(int a); };", "API"),
        (Cpp, "class API M { public: explicit M(int a = f(1), char b = ')') : a(a) {} int a; } UNUSED;", "API"),
        (Cpp, "class API M { M() = default; int f() { return 1; } virtual ~M() {} };", "API"),
        (Cpp, "struct API M { int a = 0xFF'FF; M(); };", "API"),
        (Cpp, "struct API M {\n  int a;  // M\n  API_INLINE M() noexcept;\n};", "API"),
        // A constructor with the look of a macro.
        (Cpp, "class API URL { URL(int port); };", "API"),
        // Controls: an ordinary class and functions.
        (Cpp, "class Mutex final { void Lock(); };", ""),
        (Cpp, "struct point make() {\n  init(1);\n  use(2);\n}", ""),
        (C, "struct FILE open(a) int a; {\n  init(1);\n}", ""),
        (C, "struct point make ARGUMENTS {\n  init(1);\n}", ""),
        (
            C,
            "struct FILE open ARGUMENTS {\n  init(1);\n  return 0;\n}",
            "",
        ),
        (Cpp, "struct POINT *make() { init(1); }", ""),
        // Objects and a list of names.
        (Cpp, "struct POINT p{1, f(2)};", ""),
        (Cpp, "struct POINT p = {f(2)};", ""),
        (Cpp, "enum class API Color { Red, Blue };", ""),
        (Cpp, "struct SQL query{R\"sql(\n query(1);\n)sql\"};", ""),
        (Cpp, "struct RGB color{0xFF'FF};\nvoid go() { color(1); f(); };", ""),
        (Cpp, "struct HOOK h{[]<%\n h(1); %>};", ""),
        (Cpp, "struct HOOK h{1, // \\\n };\n h(1); };", ""),
        (Cpp, "struct HOOK h{[](int a) { h(a); }};", ""),
        // The macro stands behind the name.
        (Cpp, "struct URL FINAL { URL(); int value(); };", ""),
        (Cpp, "struct API URL FINAL { ~URL(); int value(); };", ""),
        (C, "typedef struct API OTHER { int a; } Data;", ""),
        // A function whose macro supplies the parameters.
        (Cpp, "struct RESULT OPEN ARGS { use(1); OPEN(2); }\nint a;", ""),
        // Data only: the entry of the class stands for its constructor.
        (
            Cpp,
            "struct API Range { int a; int (*f)(int); int b GUARDED_BY(mu); };",
            "",
        ),
        (Cpp, "struct API Range { Range() = default; int a; };", ""),
        (Cpp, "struct API R { constexpr R() noexcept(true) /* x */ = default; ~R() = default; };", ""),
        (Cpp, "struct API R { R(const R&) = delete; int a = init(); };", ""),
        (Cpp, "struct API R { int a = init(); static_assert(sizeof(int) == 4); };", ""),
        (Cpp, "struct API R { friend void use(R r); using F = void(R); R* next(R r); };", ""),
        // In a C file `class` is a type like any other.
        (C, "class API Mutex { Mutex(); };", ""),
        // The grammar knows these.
        (Cpp, "struct __attribute__((packed)) P { P(); };", ""),
        (Cpp, "struct alignas(8) P { P(); };", ""),
        // No code.
        (Cpp, "// struct API P { P(); };\n", ""),
        (Cpp, "/* struct API P { P(); }; */\n", ""),
        (Cpp, "auto s = \"struct API P { P(); };\";", ""),
        (Cpp, "#define ONE struct API P { \\\n  P(); };\n", ""),
        (Cpp, "struct API P { P();", ""),
        (Language::Java, "class API P { P(); }", ""),
    ];
    for (language, source, expected) in blanked {
        let given = without_class_macros(source, language);
        assert_eq!(given.len(), source.len(), "{source}");
        let gone: Vec<usize> = (0..source.len())
            .filter(|&at| given.as_bytes()[at] != source.as_bytes()[at])
            .collect();
        let gone = match (gone.first(), gone.last()) {
            (Some(&first), Some(&last)) => &source[first..=last],
            _ => "",
        };
        assert_eq!(gone, expected, "{source}");
    }
}

#[test]
fn a_class_with_a_macro_is_a_class() {
    let bare = STATUS.replace("API_EXPORT ", "");
    for source in [STATUS, &bare] {
        let file = ParsedFile::parse("a.cc", source, Language::Cpp).unwrap();
        assert_eq!(file.source, source);
        assert_eq!(file.parse_error_count, 0, "{source}");
        assert_eq!(functions(&file), ["Status::Status", "Status::ok"]);
        let types = TypeDatabase::from_parsed_files(&BTreeMap::from([("a.cc".into(), file)]));
        let class = &types.records["Status"];
        assert_eq!(class.bases, ["Base"]);
        assert_eq!(class.fields.len(), 1, "{:?}", class.fields);
    }
    // The header of a library is read as C.
    let header = ParsedFile::parse("a.h", OPTIONS, Language::C).unwrap();
    assert!(functions(&header).is_empty());
    // Control: functions stay. With a macro for a parameter list the name is that of the macro.
    let source = "struct point make() {\n  init(1);\n}\nvoid encode ARGUMENTS {\n  init(1);\n}\n";
    let file = ParsedFile::parse("a.c", source, Language::C).unwrap();
    assert_eq!(functions(&file), ["::make", "::ARGUMENTS"]);
}
