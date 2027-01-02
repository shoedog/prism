pub const CALLER: &str = "caller.ts";
pub const CALLER_NAME: &str = "invoke";

const BASE: &str = "export class Base {}\n";
const BASE_WITH_METHOD: &str = "export class Base {\n  m() { return 1; }\n}\n";
const PROVIDER: &str = "import { Base } from './base';\nexport class Provider extends Base {}\n";
const BARREL: &str = "export { Provider } from './provider';\n";

pub const INITIAL: &[(&str, &str)] = &[
    ("base.ts", BASE),
    (
        "provider.ts",
        "import { Base } from './base';\nexport class Provider extends Base {\n  m() { return 1; }\n}\n",
    ),
    ("barrel.ts", BARREL),
    ("replacement.ts", "export class Provider {\n  m() { return 2; }\n}\n"),
    ("alternate.ts", "export class Alternate {\n  m() { return 3; }\n}\n"),
    (
        CALLER,
        "import type { Provider } from './barrel';\nimport type { Alternate } from './alternate';\nexport class Caller {\n  f!: Provider;\n  invoke() { return this.f.m(); }\n}\n",
    ),
];

pub const INITIAL_TARGET: (&str, usize) = ("provider.ts", 3);

pub struct Edit {
    pub name: &'static str,
    pub files: &'static [(&'static str, &'static str)],
    pub target: Option<(&'static str, usize)>,
}

pub const EDITS: &[Edit] = &[
    Edit {
        name: "move the method to the base",
        files: &[("provider.ts", PROVIDER), ("base.ts", BASE_WITH_METHOD)],
        target: Some(("base.ts", 2)),
    },
    Edit {
        name: "remove the method",
        files: &[("base.ts", BASE)],
        target: None,
    },
    Edit {
        name: "restore the method",
        files: &[("base.ts", BASE_WITH_METHOD)],
        target: Some(("base.ts", 2)),
    },
    Edit {
        name: "redirect the barrel",
        files: &[("barrel.ts", "export { Provider } from './replacement';\n")],
        target: Some(("replacement.ts", 2)),
    },
    Edit {
        name: "change the field type",
        files: &[(
            CALLER,
            "import type { Provider } from './barrel';\nimport type { Alternate } from './alternate';\nexport class Caller {\n  f!: Alternate;\n  invoke() { return this.f.m(); }\n}\n",
        )],
        target: Some(("alternate.ts", 2)),
    },
];
