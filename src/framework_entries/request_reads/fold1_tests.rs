//! S2 fold 1 (lane 6 port, Refs #845): the refusals E1 to E4 and E6 and the registration flag E5
//! of the round-1 fold, one test per fixture.
//!
//! Every fixture and the script's rows for it are frozen in `fold1_cases.rs`, generated from the
//! frozen script's own output (`port/s2/fold1/oracle_fold1.py`, GATE all-on, the REAL
//! `_hp_installable`). Each test states what the reader prints for the fixture and checks the
//! contract on every fixture: no registration whose `formals_classified` flag is true and no read
//! that the script lacks (a key the script lacks is looser, whatever the reader's reason).
//!
//! - E1: a leading starred attribute or subscript (`*f.x, y = ..`, `[*q[0]]`) is parsed by
//!   tree-sitter as an attribute or subscript of a `list_splat`, which Python cannot produce; the
//!   census refuses the file.
//! - E2: a handler whose definition holds a type-parameter list (a `type` alias, `class` or `def`
//!   with `[..]`) yields no read; `type A = q` keeps its read.
//! - E3: a handler whose function node ends after comment-only lines past its last token yields
//!   no registration and no read; a comment on the last token's line is part of the script's span.
//! - E4: the same misparse with a call (`[*q()]`) is refused like E1; `(*q.a, 1)`, `g(*q.a)` and
//!   `[*q]` parse as Python reads them and stay equal.
//! - E5: every registration row says whether every formal of its site is classified `Scalar` or
//!   `Inert` against that site's captures; a consumer reads only rows where it is true.
//! - E6: an `ascii` cookie with a byte above 0x7F, or a UTF-8 BOM with a cookie other than
//!   `utf-8`, refuses the file (Python's `detect_encoding` and decode refuse it).
use super::fold1_cases::{Case, ReadKey, Reg, CASES};
use super::read_tests::produce;
use super::rows::registration_row;
use super::{Read, Registration};

/// What the reader prints for a fixture.
#[derive(Clone, Copy, Debug)]
enum Expect {
    /// The script's registrations and reads.
    Equal,
    /// No registration and no read (stricter where the script has rows).
    Nothing,
    /// The script's registrations, no read (stricter where the script reads).
    NoReads,
    /// The script's registrations and reads, every row's flag true.
    Classified,
    /// No read; every registration row carries the flag false.
    Unclassified,
}

fn case(label: &str) -> &'static Case {
    CASES.iter().find(|case| case.label == label).unwrap()
}

/// The row's E5 flag as the reader prints it; a missing field reads as true (fails closed for the
/// contract check).
fn flag(registration: &Registration) -> Option<bool> {
    let row = serde_json::to_value(registration_row(registration)).unwrap();
    row.get("formals_classified").and_then(|v| v.as_bool())
}

type Key = (String, String, usize, usize, usize, usize);

fn reg_key(registration: &Registration) -> Key {
    (
        registration.callback.name.clone(),
        registration.method.clone(),
        registration.line,
        registration.column,
        registration.callback.start_byte,
        registration.callback.end_byte,
    )
}

fn read_key(read: &Read) -> ReadKey {
    let callback = &read.callback;
    (
        read.line,
        read.column,
        callback.start_byte,
        callback.end_byte,
    )
}

fn check(label: &str, expect: Expect) {
    let case = case(label);
    let (registrations, reads) = produce(&[("x.py", case.source)]);
    let mut regs: Vec<Key> = registrations.iter().map(reg_key).collect();
    regs.sort();
    let mut keys: Vec<ReadKey> = reads.iter().map(read_key).collect();
    keys.sort();
    let own = |&(name, method, line, column, start, end): &Reg| {
        (name.to_owned(), method.to_owned(), line, column, start, end)
    };
    let mut script_regs: Vec<Key> = case.registrations.iter().map(own).collect();
    script_regs.sort();
    let mut script_reads = case.reads.to_vec();
    script_reads.sort();
    // The contract on every fixture: never looser.
    for registration in &registrations {
        let key = reg_key(registration);
        let classified = flag(registration).unwrap_or(true);
        assert!(
            !classified || script_regs.contains(&key),
            "{label}: classified registration {key:?} the script lacks"
        );
    }
    for key in &keys {
        assert!(
            script_reads.contains(key),
            "{label}: read {key:?} the script lacks"
        );
    }
    match expect {
        Expect::Equal => {
            assert_eq!(regs, script_regs, "{label}: registrations");
            assert_eq!(keys, script_reads, "{label}: reads");
        }
        Expect::Nothing => {
            assert_eq!(regs, Vec::<Key>::new(), "{label}: registrations");
            assert_eq!(keys, [], "{label}: reads");
        }
        Expect::NoReads => {
            assert_eq!(regs, script_regs, "{label}: registrations");
            assert_eq!(keys, [], "{label}: reads");
        }
        Expect::Classified => {
            assert_eq!(regs, script_regs, "{label}: registrations");
            assert_eq!(keys, script_reads, "{label}: reads");
            for registration in &registrations {
                assert_eq!(flag(registration), Some(true), "{label}: flag");
            }
        }
        Expect::Unclassified => {
            assert_eq!(keys, [], "{label}: reads");
            for registration in &registrations {
                assert_eq!(flag(registration), Some(false), "{label}: flag");
            }
        }
    }
}

macro_rules! fixtures {
    ($($name:ident: $expect:ident,)*) => {
        $(
            #[test]
            fn $name() {
                check(stringify!($name), Expect::$expect);
            }
        )*

        /// Every frozen fixture has a test.
        #[test]
        fn every_fixture_has_a_test() {
            let named = [$(stringify!($name)),*];
            for case in CASES {
                assert!(named.contains(&case.label), "{} has no test", case.label);
            }
        }
    };
}

fixtures! {
    // E1 (Sonnet r1 F1). script: no rows at module level (the census sees the member write of
    // `f` or `r`); the handler-body forms have a registration and the `return q` read, which the
    // reader withholds with the file (stricter).
    f1_module_star_attr_after: Nothing,
    f1_module_star_attr_receiver: Nothing,
    f1_module_list_star_sub: Nothing,
    f1_module_paren_star: Nothing,
    f1_module_nested: Nothing,
    f1_module_chained: Nothing,
    f1_module_for_list: Nothing,
    f1_body_star_attr: Nothing,
    f1_body_star_call_sub: Nothing,
    f1_ctl_star_not_first: Equal,
    f1_ctl_for_bare_tuple: Equal,
    f1_ctl_plain_attr: Equal,
    // E2 (sol r1 finding 1). script: `return q` only, or (under `match`) no read; the reader
    // reads nothing in a handler with a type-parameter list (stricter on the controls that have
    // one), and keeps `type A = q` (no list) and a module-level alias.
    tp_alias_in_body: NoReads,
    tp_alias_bound: NoReads,
    tp_alias_second_param: NoReads,
    tp_match_def: NoReads,
    tp_match_class: NoReads,
    tp_match_async_def: NoReads,
    tp_match_alias: NoReads,
    tp_ctl_alias_no_params: Equal,
    tp_ctl_alias_module_level: Equal,
    tp_ctl_def_outside_match: NoReads,
    tp_ctl_other_name: NoReads,
    tp_ctl_paramspec: NoReads,
    // E3 (sol r1 finding 2). script: the callback ends at the last token; the reader's function
    // node ends after the trailing comment-only lines, so it withholds the handler (stricter).
    span_ind_comment: Nothing,
    span_ind_comment_nonl: Nothing,
    span_ind8_comment: Nothing,
    span_tab_comment: Nothing,
    span_ind_comment_then_def: Nothing,
    span_nested_suite_comment: Nothing,
    span_nested_suite_inner_comment: Nothing,
    span_blank_then_comment: Nothing,
    span_comment_then_blank: Nothing,
    span_two_comments: Nothing,
    span_continuation_col0_comment: Nothing,
    span_crlf: Nothing,
    span_ctl_blank_lines: Equal,
    span_ctl_ws_line: Equal,
    span_ctl_formfeed_line: Equal,
    span_ctl_col0_comment: Equal,
    // A same-line trailing comment is inside the script's callback span too.
    span_ctl_same_line_comment: Equal,
    span_ctl_semicolon: Equal,
    // E4 (H1 shape A). script: no read of the starred chain (or a longer chain); the reader read
    // its root. The census refuses the file (stricter on the script's `return q` read).
    star_list_attr: Nothing,
    star_list_attr_return: Nothing,
    star_set_attr: Nothing,
    star_subscript_tuple_attr: Nothing,
    star_list_deep_chain: Nothing,
    star_list_call: Nothing,
    star_for_iter_list: Nothing,
    star_list_sub_chain: Nothing,
    star_ctl_list_method: Nothing,
    star_ctl_tuple: Equal,
    star_ctl_call_arg: Equal,
    star_ctl_list_name: Equal,
    // E5 (sol r1 finding 5). script: no registration (a K4 branch S2 does not decide refuses the
    // site); the reader may keep the row, flagged false, and reads nothing.
    e5_list_int_captured: Unclassified,
    e5_union_list_none_captured: Unclassified,
    e5_upload_pipe_captured: Unclassified,
    e5_upload_optional_captured: Unclassified,
    e5_upload_union_captured: Unclassified,
    e5_dict_subscript_captured: Unclassified,
    e5_model_captured: Unclassified,
    e5_list_bound_default_captured: Unclassified,
    e5_annotated_query_captured: Unclassified,
    e5_annotated_query_uncaptured_nodefault: Unclassified,
    e5_self_captured: Classified,
    e5_cls_annotated_list: Classified,
    e5_ctl_scalar_captured: Classified,
    e5_ctl_bare_dict_captured: Nothing,
    e5_ctl_uncaptured_scalar_pair: Classified,
    // E6 (sol r1 finding 3, the decode half). script: `detect_encoding` or the decode refuses.
    e6_ascii_cookie_nonascii: Nothing,
    e6_bom_cookie_utf8_nodash: Nothing,
    e6_bom_cookie_ascii: Nothing,
    e6_ascii_cookie_ascii: Equal,
    e6_bom_cookie_utf_8_underscore: Equal,
    e6_bom_cookie_utf8_sig: Equal,
    e6_bom_cookie_utf_8: Equal,
    e6_bom_no_cookie: Equal,
}
