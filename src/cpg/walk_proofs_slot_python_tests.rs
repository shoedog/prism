//! Rule (iv) for Python: the implicit receiver offset, built-in descriptors, decorators,
//! `*args`/`**kwargs`, keywords and defaults. A control (admitted) sits beside each refusal.

use petgraph::graph::NodeIndex;

use super::walk_proofs_dispatch_tests::Case;
use super::walk_proofs_slot_tests::{
    assert_admitted, assert_refused, at, ensure_edge, files_case, var,
};
use super::VarAccess::{Def, Use};
use crate::languages::Language;

/// `t` flows from `call` into the formal spelled `formal` (`needle`, byte offset of the name in
/// it) and on to the sink `os.system(SINK)`.
fn probe(
    src: &str,
    call: &str,
    (needle, delta): (&str, usize),
    sink: &str,
) -> (Case, NodeIndex, NodeIndex) {
    let mut case = files_case(Language::Python, "py", &[("a", src)]);
    let root = var(&case.cpg, "a.py", at(src, "t = acquire", 0), Def);
    let rel = ["(t", " t", "=t"]
        .iter()
        .find_map(|m| call.find(m))
        .unwrap()
        + 1;
    let from = var(&case.cpg, "a.py", at(src, call, rel), Use);
    let to = var(&case.cpg, "a.py", at(src, needle, delta), Def);
    ensure_edge(&mut case.cpg, from, to);
    let sink = var(
        &case.cpg,
        "a.py",
        at(src, &format!("os.system({sink})"), 10),
        Use,
    );
    (case, root, sink)
}

const HEAD: &str = "import os\n\n";
const TAIL: &str = "\ndef main():\n    t = acquire()\n";

fn class(decorators: &str, signature: &str, body: &str, call: &str) -> String {
    format!("{HEAD}class Runner:\n{decorators}    def run({signature}):\n        {body}\n{TAIL}    {call}\n")
}

/// A method of `Runner` with `pre` (module-level text) and `decorators` (indented lines).
fn class_with(pre: &str, decorators: &str, signature: &str, body: &str, call: &str) -> String {
    format!("{HEAD}{pre}class Runner:\n{decorators}    def run({signature}):\n        {body}\n{TAIL}    {call}\n")
}

fn function(pre: &str, decorators: &str, signature: &str, body: &str, call: &str) -> String {
    format!("{HEAD}{pre}{decorators}def run({signature}):\n    {body}\n{TAIL}    {call}\n")
}

const DISCARD: &str =
    "def discard(fn):\n    def wrapper(x):\n        return fn('fixed')\n    return wrapper\n";
const FORWARD: &str = "def passthrough(fn):\n    def wrapper(self, x):\n        return fn(self, x)\n    return wrapper\n\n";

/// A method called through `self` from a method of the same class.
fn via_self(pre: &str, decorators: &str, signature: &str, body: &str) -> String {
    format!("{HEAD}{pre}class Runner:\n{decorators}    def run({signature}):\n        {body}\n\n    def entry(self):\n        t = acquire()\n        self.run(t)\n")
}

/// The fixture for one Python case: its flow `t -> formal -> sink`, judged by `verdict`.
macro_rules! py_cases {
    ($($name:ident: $src:expr, $call:literal, ($needle:literal, $delta:literal), $sink:literal, $verdict:ident;)*) => {$(
        #[test]
        fn $name() {
            let src: String = $src;
            let (case, root, sink) = probe(&src, $call, ($needle, $delta), $sink);
            $verdict(stringify!($name), &case, root, sink);
        }
    )*};
}

py_cases! {
    classmethod_through_the_class_binds_cls_and_feeds_x:
        class("    @classmethod\n", "cls, x", "os.system(cls); os.system(x)", "Runner.run(t)"),
        "Runner.run(t)", ("x):", 0), "x", assert_admitted;
    classmethod_actual_zero_never_enters_cls:
        class("    @classmethod\n", "cls, x", "os.system(cls); os.system(x)", "Runner.run(t)"),
        "Runner.run(t)", ("cls, x", 0), "cls", assert_refused;
    plain_method_through_the_class_has_offset_zero:
        class("", "self, x", "os.system(self); os.system(x)", "Runner.run(t)"),
        "Runner.run(t)", ("x):", 0), "x", assert_refused;
    plain_method_through_the_class_with_explicit_self_feeds_x:
        class("", "self, x", "os.system(self); os.system(x)", "Runner.run(Runner(), t)"),
        "Runner.run(Runner(), t)", ("x):", 0), "x", assert_admitted;
    staticmethod_through_the_class_has_no_receiver:
        class("    @staticmethod\n", "cmd", "os.system(cmd)", "Runner.run(t)"),
        "Runner.run(t)", ("cmd)", 0), "cmd", assert_admitted;
    staticmethod_second_formal_is_not_actual_zero:
        class("    @staticmethod\n", "a, cmd", "os.system(a); os.system(cmd)", "Runner.run(t, 0)"),
        "Runner.run(t, 0)", ("cmd)", 0), "cmd", assert_refused;
    staticmethod_first_formal_is_actual_zero:
        class("    @staticmethod\n", "a, cmd", "os.system(a); os.system(cmd)", "Runner.run(t, 0)"),
        "Runner.run(t, 0)", ("a, cmd", 0), "a", assert_admitted;
    staticmethod_named_self_is_an_explicit_keyword:
        class("    @staticmethod\n", "self", "os.system(self)", "Runner.run(self=t)"),
        "Runner.run(self=t)", ("self):", 0), "self", assert_admitted;
    staticmethod_keyword_does_not_enter_the_preceding_formal:
        class("    @staticmethod\n", "self, x", "os.system(self); os.system(x)", "Runner.run('clean', x=t)"),
        "Runner.run('clean', x=t)", ("self, x", 0), "self", assert_refused;
    classmethod_keyword_with_unconventional_receiver_name:
        class("    @classmethod\n", "receiver, x", "os.system(x)", "Runner.run(x=t)"),
        "Runner.run(x=t)", ("x):", 0), "x", assert_admitted;
    plain_instance_call_through_self_offsets_the_receiver:
        via_self("", "", "self, cmd", "os.system(cmd)"),
        "self.run(t)", ("cmd)", 0), "cmd", assert_admitted;
    plain_instance_call_never_feeds_the_receiver:
        via_self("", "", "self, cmd", "os.system(self); os.system(cmd)"),
        "self.run(t)", ("self, cmd", 0), "self", assert_refused;
    staticmethod_through_self_has_no_receiver:
        via_self("", "    @staticmethod\n", "cmd", "os.system(cmd)"),
        "self.run(t)", ("cmd)", 0), "cmd", assert_admitted;
    classmethod_through_self_offsets_cls:
        via_self("", "    @classmethod\n", "cls, cmd", "os.system(cmd)"),
        "self.run(t)", ("cmd)", 0), "cmd", assert_admitted;
    staticmethod_shadowed_by_a_module_function_is_not_the_builtin:
        class_with("def staticmethod(f):\n    return f\n\n", "    @staticmethod\n", "cmd", "os.system(cmd)", "Runner.run(t)"),
        "Runner.run(t)", ("cmd)", 0), "cmd", assert_refused;
    classmethod_shadowed_in_the_class_body_is_not_the_builtin:
        class_with("", "    classmethod = staticmethod\n    @classmethod\n", "cls, x", "os.system(x)", "Runner.run(t)"),
        "Runner.run(t)", ("x):", 0), "x", assert_refused;
    classmethod_shadowed_by_a_module_function_is_not_the_builtin:
        class_with("def classmethod(f):\n    return f\n\n", "    @classmethod\n", "cls, x", "os.system(x)", "Runner.run(t)"),
        "Runner.run(t)", ("x):", 0), "x", assert_refused;
    stacked_decorators_prove_no_descriptor:
        class_with("def wrap(f):\n    return f\n\n", "    @classmethod\n    @wrap\n", "cls, x", "os.system(x)", "Runner.run(t)"),
        "Runner.run(t)", ("x):", 0), "x", assert_refused;
    nonbuiltin_decorator_on_a_method_refuses_even_when_it_forwards:
        format!("{HEAD}{FORWARD}class Runner:\n    @passthrough\n    def run(self, cmd):\n        os.system(cmd)\n\n    def entry(self):\n        t = acquire()\n        self.run(t)\n"),
        "self.run(t)", ("cmd)", 0), "cmd", assert_refused;
    nonbuiltin_decorator_on_a_function_refuses:
        function(DISCARD, "@discard\n", "x", "os.system(x)", "run(t)"),
        "run(t)", ("run(x)", 4), "x", assert_refused;
    undecorated_function_control:
        function("", "", "x", "os.system(x)", "run(t)"),
        "run(t)", ("run(x)", 4), "x", assert_admitted;
    star_args_formal_refuses:
        function("", "", "*args", "os.system(args)", "run(t)"),
        "run(t)", ("args):", 0), "args", assert_refused;
    kwargs_formal_refuses:
        function("", "", "**kw", "os.system(kw)", "run(k=t)"),
        "run(k=t)", ("kw):", 0), "kw", assert_refused;
    star_call_prefix_refuses_the_wrong_formal:
        function("", "", "a, b", "os.system(a); os.system(b)", "run(*[], t)"),
        "run(*[], t)", ("b)", 0), "b", assert_refused;
    star_call_prefix_refuses_even_formal_a:
        function("", "", "a, b", "os.system(a); os.system(b)", "run(*[], t)"),
        "run(*[], t)", ("a, b", 0), "a", assert_refused;
    star_call_later_expansion_leaves_the_fixed_prefix:
        function("", "", "a, b", "os.system(a); os.system(b)", "run(t, *[])"),
        "run(t, *[])", ("a, b", 0), "a", assert_admitted;
    keyword_argument_binds_by_name:
        function("", "", "x", "os.system(x)", "run(x=t)"),
        "run(x=t)", ("x):", 0), "x", assert_admitted;
    keyword_only_formal_binds_by_name:
        function("", "", "*, cmd", "os.system(cmd)", "run(cmd=t)"),
        "run(cmd=t)", ("cmd):", 0), "cmd", assert_admitted;
    supplied_positional_replaces_the_default:
        function("", "", "x='fixed'", "os.system(x)", "run(t)"),
        "run(t)", ("x='fixed'", 0), "x", assert_admitted;
    supplied_positional_replaces_a_none_default:
        function("", "", "x=None", "os.system(x)", "run(t)"),
        "run(t)", ("x=None", 0), "x", assert_admitted;
    omitted_argument_takes_the_python_default:
        function("", "", "a, x='fixed'", "os.system(a); os.system(x)", "run(t)"),
        "run(t)", ("x='fixed'", 0), "x", assert_refused;
    positional_only_first_formal_takes_actual_zero:
        function("", "", "a, /, b", "os.system(a); os.system(b)", "run(t, 0)"),
        "run(t, 0)", ("a, /", 0), "a", assert_admitted;
    positional_only_separator_is_not_a_formal:
        function("", "", "a, /, b", "os.system(a); os.system(b)", "run(0, t)"),
        "run(0, t)", ("b)", 0), "b", assert_admitted;
    positional_only_second_formal_is_not_actual_zero:
        function("", "", "a, /, b", "os.system(a); os.system(b)", "run(t, 0)"),
        "run(t, 0)", ("b)", 0), "b", assert_refused;
}
