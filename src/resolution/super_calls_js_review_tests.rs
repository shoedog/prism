use super::{check, A, S};

#[test]
fn js_super_call_review_own_and_members() {
    check(&[
        (
            "js-duplicate-own",
            &[(
                "case.js",
                r#"class Base {
  m() { return 'base' }
}
class Child extends (Base) {
  m() { return 1 }
  m() { return 2 }
  go() { return super.m() }
}
console.log(new Child().go())
"#,
            )],
            "super.m(",
            &["case.js:2"],
        ),
        (
            "js-own-computed",
            &[(
                "case.js",
                r#"class External extends Object {
  m() { return 'external' }
}
const x = 'other'
class Child extends (External) {
  [x]() {}
  m() { return 'child' }
  go() { return super.m() }
}
console.log(new Child().go())
"#,
            )],
            "super.m(",
            &["case.js:2"],
        ),
        (
            "js-fallback-field",
            &[(
                "case.js",
                r#"class External extends Object {
  static m() { return 'external' }
}
class Child extends (External) {
  static m = 'field'
  static m() { return 'child method' }
  static go() { return super.m() }
}
console.log(Child.go())
"#,
            )],
            "super.m(",
            &["case.js:2"],
        ),
        (
            "js-static-field",
            &[(
                "case.js",
                r#"class Parent {
  static m() { return 'method' }
}
class Base extends Parent {
  static m = () => 'field'
}
class Child extends Base {
  static go() { return super.m() }
}
console.log(Child.go())
"#,
            )],
            "super.m(",
            &["case.js:2", "case.js:5"],
        ),
        (
            "ts-declare-static",
            &[(
                "case.ts",
                r#"class Root {
  static m() { return 'root' }
}
class Base extends Root {
  // Type-only declaration of the inherited property.
  declare static m: typeof Root.m;
}
class Child extends Base {
  static go() { return super.m() }
}
console.log(Child.go())
"#,
            )],
            "super.m(",
            &["case.ts:2!"],
        ),
        (
            "js-computed",
            &[(
                "case.js",
                r#"class Base {
  m() { return 'literal' }
  [Symbol.for('m').description]() { return 'computed' }
}
class Child extends Base {
  go() { return super.m() }
}
console.log(new Child().go())
"#,
            )],
            "super.m(",
            &["case.js:2"],
        ),
        (
            "js-static-block-override",
            &[(
                "case.js",
                r#"class Base {
  static m() { return 'method' }
  static { this.m = () => 'block' }
}
class Child extends Base {
  static go() { return super.m() }
}
console.log(Child.go())
"#,
            )],
            "super.m(",
            &["case.js:2"],
        ),
        (
            "js-child-proto",
            &[(
                "case.js",
                r#"class Base {
  m() { return 'base' }
}
class Other {
  m() { return 'other' }
}
class Child extends Base {
  go() { return super.m() }
}
Object.setPrototypeOf(Child.prototype, Other.prototype)
console.log(new Child().go())
"#,
            )],
            "super.m(",
            &["case.js:2"],
        ),
    ]);
}

#[test]
fn js_super_call_review_exports() {
    check(&[
        (
            "js-anonymous-default",
            &[
                (
                    "child.mjs",
                    r#"import Base from './base.mjs';
class Child extends Base {
  m() { return super.m() }
}
console.log(new Child().m())
"#,
                ),
                (
                    "base.mjs",
                    r#"export default class {
  m() { return 'base' }
}
"#,
                ),
            ],
            "super.m(",
            &["base.mjs:2!"],
        ),
        (
            "ts-abstract-alias",
            &[
                (
                    "child.ts",
                    r#"import {Alias} from './base';
class Child extends Alias {
  m() { return super.m() }
}
console.log(new Child().m())
"#,
                ),
                (
                    "base.ts",
                    r#"abstract class Base {
  m() { return 'base' }
}
export {Base as Alias};
"#,
                ),
            ],
            "super.m(",
            &["base.ts:2!"],
        ),
        (
            "js-duplicate-star",
            &[
                (
                    "child.mjs",
                    r#"import {Base} from './index.mjs';
class Child extends Base {
  m() { return super.m() }
}
console.log(new Child().m())
"#,
                ),
                (
                    "a.mjs",
                    r#"export {Base} from './base.mjs';
"#,
                ),
                (
                    "b.mjs",
                    r#"export * from './base.mjs';
"#,
                ),
                (
                    "base.mjs",
                    r#"export class Base {
  m() { return 'base' }
}
"#,
                ),
                (
                    "index.mjs",
                    r#"export * from './a.mjs';
export * from './b.mjs';
"#,
                ),
            ],
            "super.m(",
            &["base.mjs:2!"],
        ),
        (
            "js-cycle-star",
            &[
                (
                    "child.mjs",
                    r#"import {Base} from './a.mjs';
class Child extends Base {
  m() { return super.m() }
}
console.log(new Child().m())
"#,
                ),
                (
                    "a.mjs",
                    r#"export * from './b.mjs';
export * from './base.mjs';
"#,
                ),
                (
                    "b.mjs",
                    r#"export * from './a.mjs';
"#,
                ),
                (
                    "base.mjs",
                    r#"export class Base {
  m() { return 'base' }
}
"#,
                ),
            ],
            "super.m(",
            &["base.mjs:2!"],
        ),
        (
            "js-masked-star",
            &[
                (
                    "child.mjs",
                    r#"import {Base} from './index.mjs';
class Child extends Base {
  m() { return super.m() }
}
console.log(new Child().m())
"#,
                ),
                (
                    "base.mjs",
                    r#"export class Base {
  m() { return 'base' }
}
"#,
                ),
                (
                    "index.mjs",
                    r#"export * from './base.mjs';
export * from './other.mjs';
"#,
                ),
                (
                    "other.mjs",
                    r#"export const Base = class {
  m() { return 'other' }
};
"#,
                ),
            ],
            "super.m(",
            &[],
        ),
    ]);
}

#[test]
fn js_super_call_review_diamond() {
    let mut files = vec![
        ("child.mjs".to_owned(), "import {Base} from './entry.mjs';\nclass Child extends Base { m() { return super.m(); } }".to_owned()),
        ("entry.mjs".to_owned(), "export * from './left0.mjs';\nexport * from './base.mjs';".to_owned()),
        ("base.mjs".to_owned(), "export class Base { m() { return 1; } }".to_owned()),
    ];
    for i in 0..30 {
        for side in ["left", "right"] {
            let next = i + 1;
            let source = if next < 30 {
                format!("export * from './left{next}.mjs';\nexport * from './right{next}.mjs';")
            } else {
                "export {};".to_owned()
            };
            files.push((format!("{side}{i}.mjs"), source));
        }
    }
    let files: Vec<_> = files
        .iter()
        .map(|(f, s)| (f.as_str(), s.as_str()))
        .collect();
    check(&[("star diamond", &files, "super.m(", &["base.mjs:1!"])]);
}

#[test]
fn js_super_call_review_positive_controls() {
    check(&[
        ("anonymous default inherits", &[
            ("child.mjs", "import Base from './base.mjs'; class Child extends Base { go() { return super.m(); } }"),
            ("base.mjs", "class Root { m() {} }\nexport default class extends Root {}"),
        ], "super.m(", &["base.mjs:1!"]),
        ("default abstract class", &[
            ("child.ts", "import Base from './base'; class Child extends Base { go() { return super.m(); } }"),
            ("base.ts", "export default abstract class Base { m() {} }"),
        ], "super.m(", &["base.ts:1!"]),
        ("well-known symbol", &[("case.js", "class Base { m() {} [Symbol.iterator]() {} }\nclass Child extends Base { go() { return super.m(); } }")],
            "super.m(", &["case.js:1!"]),
        ("shadowed Symbol", &[("case.js", "const Symbol = {iterator: 'm'};\nclass Base { m() {} [Symbol.iterator]() {} }\nclass Child extends Base { go() { return super.m(); } }")],
            "super.m(", &["case.js:2"]),
        ("fallback excludes own field function", &[("case.js", "class Base { static m() {} }\nclass Child extends (Base) {\nstatic m = () => 1;\nstatic go() { return super.m(); }\n}")],
            "super.m(", &["case.js:1"]),
        ("caller decorator alone", &[("case.ts", "class Base { m() {} }\n@sealed class Child extends Base { go() { return super.m(); } }")],
            "super.m(", &["case.ts:1!"]),
    ]);
}

#[test]
fn js_super_call_fold_mutable_path() {
    let base = "export class Base {\n  run() {}\n  static run() {}\n}";
    let child = ("a.ts", A);
    let static_child = ("a.ts", "import { Base } from './base';\nclass A extends Base { static go() { return super.run(); } }");
    let bracket = format!("{base}\nBase['prototype'].run = other;");
    let comment = format!("{base}\nBase /* gap */ .prototype.run = other;");
    let reparent = format!("{base}\nObject.setPrototypeOf(Base, other);");
    let base_block = base.replace("  run()", "  static { initialize(); }\n  run()");
    let caller_block = A.replace("  run(x)", "  static { initialize(); }\n  run(x)");
    let proto = format!("{base}\nBase.__proto__ = other;");
    let mention =
        format!("{base}\n// no-prototype-builtins, prototype, setPrototypeOf\nconst prototypes = 'a prototype';");
    check(&[
        (
            "bracket key",
            &[child, ("base.ts", &bracket)],
            S,
            &["base.ts:2"],
        ),
        (
            "comment gap",
            &[child, ("base.ts", &comment)],
            S,
            &["base.ts:2"],
        ),
        (
            "reparent ancestor",
            &[static_child, ("base.ts", &reparent)],
            S,
            &["base.ts:3"],
        ),
        (
            "ancestor static block for instance call",
            &[child, ("base.ts", &base_block)],
            S,
            &["base.ts:3"],
        ),
        (
            "calling-class static block",
            &[("a.ts", &caller_block), ("base.ts", base)],
            S,
            &["base.ts:2"],
        ),
        (
            "dunder proto",
            &[static_child, ("base.ts", &proto)],
            S,
            &["base.ts:3"],
        ),
        (
            "a comment, a longer name and a sentence",
            &[child, ("base.ts", &mention)],
            S,
            &["base.ts:2!"],
        ),
        (
            "instance control",
            &[child, ("base.ts", base)],
            S,
            &["base.ts:2!"],
        ),
        (
            "static control",
            &[static_child, ("base.ts", base)],
            S,
            &["base.ts:3!"],
        ),
    ]);
}

#[test]
fn js_super_call_fold_ambient_claims() {
    let child = ("a.ts", A);
    let base = "export class Base {\n  run() {}\n}";
    let ambient = format!("{base}\nexport declare const buildId: string;\nexport declare function version(): string;\nexport declare namespace Meta {{}}\nexport declare class Version {{}}");
    let unknown =
        format!("{base}\nexport declare global {{ interface Window {{ buildId: string }} }}");
    let missing_name = format!("{base}\nexport declare const ;");
    let truncated = format!("{base}\nexport declare function buildId(");
    check(&[
        (
            "named ambient exports",
            &[child, ("base.ts", &ambient)],
            S,
            &["base.ts:2!"],
        ),
        (
            "named ambient exports through a barrel",
            &[
                child,
                ("base.ts", "export * from './impl';"),
                ("impl.ts", &ambient),
            ],
            S,
            &["impl.ts:2!"],
        ),
        (
            "unread claim keeps the method",
            &[child, ("base.ts", &unknown)],
            S,
            &["base.ts:2"],
        ),
        (
            "missing ambient name",
            &[child, ("base.ts", &missing_name)],
            S,
            &["base.ts:2"],
        ),
        (
            "recovered ambient declaration",
            &[child, ("base.ts", &truncated)],
            S,
            &["base.ts:2"],
        ),
        ("control", &[child, ("base.ts", base)], S, &["base.ts:2!"]),
    ]);
}

#[test]
fn js_super_call_fold_escaped_keys() {
    let source = r"class Base {
  run() {}
  r\u0075n() {}
}
class Child extends Base { go() { return super.run(); } }";
    let control = source.replace(r"r\u0075n", "other");
    check(&[
        ("escaped duplicate", &[("a.js", source)], S, &["a.js:2"]),
        (
            "ordinary other name",
            &[("a.js", &control)],
            S,
            &["a.js:2!"],
        ),
    ]);
}
