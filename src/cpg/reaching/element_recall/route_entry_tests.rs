//! #998 routes from an indexed store into one newly enclosing try or with statement.
use super::route::{routes, Refused, Route, Unsupported, Why};
use super::{scan_file, Role, WriteKind, WriteRefusal};
use crate::ast::ParsedFile;
use crate::languages::Language;

const STORE: &str = "    d[k] = t\n";
const TRY: &str = "    try:\n";
const FINALLY: &str = "    finally:\n        pass\n";
const WITH: &str = "    with manager():\n";
const ARG: &str = "sink(d)";
const HEADER: &str = "patch(d)";

fn program(body: &str) -> String {
    format!("def case(t, k, manager, patch, ready):\n    d = {{}}\n{body}")
}

fn async_program(body: &str) -> String {
    format!("async {}", program(body))
}

fn parse(source: &str) -> ParsedFile {
    let parsed = ParsedFile::parse("case.py", source, Language::Python).unwrap();
    assert!(!parsed.tree.root_node().has_error(), "{source}");
    parsed
}

fn marked_route(source: &str, read: &str, role: Role) -> Route {
    let parsed = parse(source);
    let scans = scan_file(&parsed);
    let mut owners = scans.iter().filter(|owner| owner.name == "case");
    let owner = owners.next().expect("missing case owner");
    assert!(owners.next().is_none(), "duplicate case owner: {source}");
    let write_at = source.find("d[k] = t").unwrap();
    let read_at = source.find(read).unwrap() + read.rfind('d').unwrap();
    let mut marked = routes(&parsed, owner).into_iter().filter(|&((w, r), _)| {
        let write = &owner.writes[w];
        let operand = &owner.operands[r];
        (write.span.start, write.span.end, write.verdict)
            == (write_at, write_at + "d[k]".len(), Ok(WriteKind::Assign))
            && (operand.span.start, operand.span.end, operand.verdict)
                == (read_at, read_at + 1, Ok(role))
    });
    let (_, route) = marked
        .next()
        .unwrap_or_else(|| panic!("missing marked W and {read:?} ({role:?}): {source}"));
    assert!(marked.next().is_none(), "duplicate marked pair: {source}");
    route
}

fn no_route(source: &str, read: &str) -> Refused {
    let route = marked_route(source, read, Role::Argument);
    let Route::Refused(refused) = route else {
        panic!("expected refusal, got {route:?}: {source}");
    };
    assert_eq!(refused.why, Why::NoRoute, "{refused:?}: {source}");
    refused
}

#[test]
fn entry_reaches_whole_operands() {
    let mut failures = Vec::new();
    let mut check = |name, source: String, read, role| {
        let route = marked_route(&source, read, role);
        if !route.is_reached() {
            failures.push(format!("{name} {read}: expected Reached, got {route:?}"));
        }
    };

    for (name, header, tail, intervening) in [
        (
            "try body",
            TRY,
            FINALLY,
            "try body with intervening statements",
        ),
        (
            "with body",
            WITH,
            "",
            "with body with intervening statements",
        ),
    ] {
        for (read, role) in [
            (ARG, Role::Argument),
            ("return d", Role::Return),
            ("value = d", Role::AssignmentRhs),
        ] {
            check(
                name,
                program(&format!("{STORE}{header}        {read}\n{tail}")),
                read,
                role,
            );
        }
        check(
            intervening,
            program(&format!(
                "{STORE}    spare = 1\n{header}        spare = 2\n        {ARG}\n{tail}"
            )),
            ARG,
            Role::Argument,
        );
    }
    check(
        "with item 0",
        program(&format!("{STORE}    with {HEADER}:\n        pass\n")),
        HEADER,
        Role::Argument,
    );
    check(
        "with item 0 with an intervening statement",
        program(&format!(
            "{STORE}    spare = 1\n    with {HEADER}:\n        pass\n"
        )),
        HEADER,
        Role::Argument,
    );

    assert!(
        failures.is_empty(),
        "{} entry routes failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn entry_refuses_suspension_before_read() {
    let expected = Route::Refused(Refused {
        why: Why::NoRoute,
        reentry_cut: false,
        killed: false,
        unproven: Vec::new(),
    });
    let mut failures = Vec::new();
    let mut check = |suspended: String, plain: String, read| {
        assert!(
            marked_route(&plain, read, Role::Argument).is_reached(),
            "plain call should reach the read: {plain}"
        );
        let route = marked_route(&suspended, read, Role::Argument);
        if route != expected {
            failures.push(format!(
                "expected {expected:?}, got {route:?}:\n{suspended}"
            ));
        }
    };

    let await_call = "await ctx.debug(1)";
    let plain_call = "ctx.debug(1)";
    let before_try =
        |call| async_program(&format!("{STORE}    {call}\n{TRY}        {ARG}\n{FINALLY}"));
    check(before_try(await_call), before_try(plain_call), ARG);
    let before_with = |call| async_program(&format!("{STORE}    {call}\n{WITH}        {ARG}\n"));
    check(before_with(await_call), before_with(plain_call), ARG);
    for (header, tail) in [(TRY, FINALLY), (WITH, "")] {
        let in_body = |call| {
            async_program(&format!(
                "{STORE}{header}        {call}\n        {ARG}\n{tail}"
            ))
        };
        check(in_body(await_call), in_body(plain_call), ARG);
    }
    let in_context = |call| {
        async_program(&format!(
            "{STORE}    {call}\n    with {HEADER}:\n        pass\n"
        ))
    };
    check(in_context(await_call), in_context(plain_call), HEADER);
    let generator = |call| program(&format!("{STORE}{WITH}        {call}\n        {ARG}\n"));
    for suspension in ["yield t", "yield from t"] {
        check(generator(suspension), generator(plain_call), ARG);
    }

    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Asserts the entry route of `read` is refused with `suspended` and reached with `plain`.
fn refused_with_matched_control(suspended: &str, plain: &str, read: &str) {
    assert!(
        marked_route(plain, read, Role::Argument).is_reached(),
        "control without suspension should reach the read: {plain}"
    );
    let route = marked_route(suspended, read, Role::Argument);
    assert!(
        matches!(&route, Route::Refused(r) if r.why == Why::NoRoute),
        "expected NoRoute refusal, got {route:?}:\n{suspended}"
    );
}

#[test]
fn suspension_outside_a_non_entry_route_keeps_the_read_reachable() {
    for body in [
        format!("{STORE}    await ctx.debug(1)\n    {ARG}\n"),
        format!("    d[k] = t or await ctx.debug(1)\n    {ARG}\n"),
    ] {
        let source = async_program(&body);
        assert!(
            marked_route(&source, ARG, Role::Argument).is_reached(),
            "{source}"
        );
    }
    let generator = program(&format!("{STORE}    yield t\n    {ARG}\n"));
    assert!(marked_route(&generator, ARG, Role::Argument).is_reached());
}

#[test]
fn entry_refuses_suspension_anywhere_in_the_owner() {
    // Owner-level certificate: a suspension before, after or beside the route refuses it.
    for body in [
        format!("{STORE}    await ctx.debug(1)\n{WITH}        {ARG}\n"),
        format!("    d[k] = t or await ctx.debug(1)\n{WITH}        {ARG}\n"),
        format!("{STORE}{TRY}        {ARG}\n        await ctx.debug(1)\n{FINALLY}"),
        format!("{STORE}{WITH}        {ARG}\n    await ctx.debug(1)\n"),
        format!(
            "{STORE}    async def nested():\n        await ctx.debug(1)\n{WITH}        {ARG}\n"
        ),
        format!(
            "{STORE}{WITH}        {ARG}\n    async def nested():\n        await ctx.debug(1)\n"
        ),
    ] {
        let source = async_program(&body);
        let route = marked_route(&source, ARG, Role::Argument);
        assert!(matches!(route, Route::Refused(_)), "{route:?}: {source}");
    }
}

#[test]
fn entry_refuses_an_await_in_a_nested_def_body_as_the_owner_level_cost() {
    // The rule is owner-level, so a suspension inside a nested def that never runs
    // between the store and the read still refuses; that cost is accepted.
    let suspended = program(&format!(
        "{STORE}    async def nested():\n        await ready()\n{WITH}        {ARG}\n"
    ));
    let plain = program(&format!(
        "{STORE}    def nested():\n        ready()\n{WITH}        {ARG}\n"
    ));
    refused_with_matched_control(&suspended, &plain, ARG);
}

#[test]
fn entry_refuses_conditional_await_in_a_with_item_or_try_body() {
    let with_item = |test| {
        async_program(&format!(
            "{STORE}    with patch(d) if {test} else manager():\n        pass\n"
        ))
    };
    refused_with_matched_control(&with_item("await ready()"), &with_item("ready()"), HEADER);
    let try_body = |test| {
        async_program(&format!(
            "{STORE}{TRY}        sink(d) if {test} else None\n{FINALLY}"
        ))
    };
    refused_with_matched_control(&try_body("await ready()"), &try_body("ready()"), ARG);
}

#[test]
fn entry_refuses_a_while_await_retest() {
    let looped = |test| {
        async_program(&format!(
            "    while {test}:\n        d[k] = t\n{TRY}        {ARG}\n{FINALLY}"
        ))
    };
    refused_with_matched_control(&looped("await ready()"), &looped("ready()"), ARG);
}

#[test]
fn entry_refuses_an_eager_default_await_in_a_nested_def() {
    let nested = |default| {
        async_program(&format!(
            "{STORE}    def nested(x={default}):\n        pass\n{TRY}        {ARG}\n{FINALLY}"
        ))
    };
    refused_with_matched_control(&nested("await ready()"), &nested("ready()"), ARG);
}

#[test]
fn entry_reaches_in_an_async_owner_that_cannot_suspend() {
    let source = async_program(&format!("{STORE}{WITH}        {ARG}\n"));
    assert!(source.starts_with("async def"));
    assert!(marked_route(&source, ARG, Role::Argument).is_reached());
}

#[test]
fn entry_refuses_generators_wherever_the_yield_sits() {
    for (suspension, plain) in [
        ("yield t", "ctx.debug(t)"),
        ("yield from t", "ctx.debug(t)"),
    ] {
        let before = |s: &str| program(&format!("    {s}\n{STORE}{WITH}        {ARG}\n"));
        let after = |s: &str| program(&format!("{STORE}{WITH}        {ARG}\n    {s}\n"));
        refused_with_matched_control(&before(suspension), &before(plain), ARG);
        refused_with_matched_control(&after(suspension), &after(plain), ARG);
    }
}

#[test]
fn entry_refuses_async_with_for_and_comprehensions() {
    let after = |stmt: &str| async_program(&format!("{STORE}{WITH}        {ARG}\n    {stmt}\n"));
    let with = |header: &str| after(&format!("{header}:\n        pass"));
    refused_with_matched_control(&with("async with manager()"), &with("with manager()"), ARG);
    let looped = |header: &str| after(&format!("{header}:\n        pass"));
    refused_with_matched_control(&looped("async for _ in t"), &looped("for _ in t"), ARG);
    let comp = |header: &str| after(&format!("r = [1 {header} t]"));
    refused_with_matched_control(&comp("async for _ in"), &comp("for _ in"), ARG);
}

#[test]
fn entry_refuses_other_regions_and_exits() {
    let cases = [
        (
            "except",
            format!("{STORE}{TRY}        raise ValueError()\n    except ValueError:\n        {ARG}\n"),
            ARG,
            Unsupported::Try,
        ),
        (
            "else",
            format!("{STORE}{TRY}        pass\n    except ValueError:\n        pass\n    else:\n        {ARG}\n"),
            ARG,
            Unsupported::Try,
        ),
        (
            "finally",
            format!("{STORE}{TRY}        pass\n    finally:\n        {ARG}\n"),
            ARG,
            Unsupported::Try,
        ),
        (
            "try exit",
            format!("{TRY}    {STORE}{FINALLY}    {ARG}\n"),
            ARG,
            Unsupported::Try,
        ),
        (
            "with item 1",
            format!("{STORE}    with manager(d), {HEADER}:\n        pass\n"),
            HEADER,
            Unsupported::With,
        ),
        (
            "with exit",
            format!("{WITH}    {STORE}    {ARG}\n"),
            ARG,
            Unsupported::With,
        ),
    ];
    for (name, body, read, kind) in cases {
        let refused = no_route(&program(&body), read);
        assert!(
            refused.unproven.iter().any(|(k, _)| *k == kind),
            "{name}: {refused:?}"
        );
    }

    let nested = program(&format!(
        "{STORE}{WITH}        try:\n            {ARG}\n        finally:\n            pass\n"
    ));
    let refused = no_route(&nested, ARG);
    assert!(
        refused
            .unproven
            .iter()
            .any(|(kind, _)| matches!(kind, Unsupported::Try | Unsupported::With)),
        "nested entry: {refused:?}"
    );

    let asynchronous = async_program(&format!("{STORE}    async with {HEADER}:\n        {ARG}\n"));
    for read in [HEADER, ARG] {
        let refused = no_route(&asynchronous, read);
        assert!(
            refused
                .unproven
                .iter()
                .any(|(kind, _)| *kind == Unsupported::With),
            "async with {read}: {refused:?}"
        );
    }
}

#[test]
fn entry_refuses_routes_killed_before_the_read() {
    for (header, tail, kind) in [
        (TRY, FINALLY, Unsupported::Try),
        (WITH, "", Unsupported::With),
    ] {
        let before = program(&format!(
            "{STORE}    d = {{}}\n{header}        {ARG}\n{tail}"
        ));
        let refused = no_route(&before, ARG);
        assert!(
            refused.killed && refused.unproven.is_empty(),
            "before {header:?}: {refused:?}"
        );

        let inside = program(&format!(
            "{STORE}{header}        d = {{}}\n        {ARG}\n{tail}"
        ));
        let refused = no_route(&inside, ARG);
        // The parent stops at the header. A walk into the body must stop at the rebind.
        assert!(
            refused.killed || refused.unproven.iter().any(|(k, _)| *k == kind),
            "inside {header:?}: {refused:?}"
        );
    }
}

#[test]
fn with_item_mutation_and_binding_do_not_supply_a_store() {
    let call = program("    with (d.__setitem__(k, t) or manager()):\n        sink(d)\n");
    let parsed = parse(&call);
    let scans = scan_file(&parsed);
    assert_eq!(scans.len(), 1, "{call}");
    assert!(scans[0].writes.is_empty(), "{call}: {:?}", scans[0].writes);
    assert!(routes(&parsed, &scans[0]).is_empty(), "{call}");

    let binding = program("    with manager() as d[k]:\n        sink(d)\n");
    let parsed = parse(&binding);
    let scans = scan_file(&parsed);
    assert_eq!(scans.len(), 1, "{binding}");
    let owner = &scans[0];
    let [write] = owner.writes.as_slice() else {
        panic!(
            "expected a single binding target: {binding}: {:?}",
            owner.writes
        );
    };
    assert_eq!(&binding[write.span.start..write.span.end], "d[k]");
    assert_eq!(write.verdict, Err(WriteRefusal::BindingTarget));
    assert!(routes(&parsed, owner).is_empty(), "{binding}");
}

#[test]
fn with_item_targets_that_rebind_the_container_stop_the_entry() {
    for (name, header) in [
        ("alias", "with manager() as d:"),
        ("tuple", "with manager() as (spare, d):"),
        ("list", "with manager() as [spare, d]:"),
        ("starred", "with manager() as (spare, *d):"),
        ("later item", "with manager(), patch() as d:"),
        ("later item walrus", "with manager(), (d := {}):"),
        ("parenthesized alias", "with (manager() as d):"),
    ] {
        let source = program(&format!("{STORE}    {header}\n        {ARG}\n"));
        let refused = no_route(&source, ARG);
        assert!(refused.killed, "{name}: {refused:?}");
    }
    let harmless = program(&format!(
        "{STORE}    with manager() as spare:\n        {ARG}\n"
    ));
    assert!(marked_route(&harmless, ARG, Role::Argument).is_reached());
    let harmless_pair = program(&format!(
        "{STORE}    with manager() as (spare, other):\n        {ARG}\n"
    ));
    assert!(marked_route(&harmless_pair, ARG, Role::Argument).is_reached());
}
