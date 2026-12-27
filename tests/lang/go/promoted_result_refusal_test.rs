//! The controls of `promoted_result_test.rs` that a missing condition breaks (#1257): each
//! program here keeps its earlier answer, except for the cases marked red.

use super::call_answers::Program;
use super::promoted_result_test::{all, bare, file, vetted, with, Is, M, P, Q, Q_ZED, TYPES, X};

// 5. Controls that a missing condition breaks. Each stays as it is.

fn nearer(client: &str, embedded: &str) -> Vec<(&'static str, String)> {
    vec![
        ("a/types.go", client.to_string()),
        (
            "a/d.go",
            format!(
                "//go:build direct\n\npackage a\n\nfunc (*{embedded}) Ping() *Other {{ return nil }}\n"
            ),
        ),
        file("a/direct.go", "func Direct(c *Client) { c.Ping().Err() }\n"),
        file(
            "a/local.go",
            "func Local(c *Client) {\n\ts := c.Ping()\n\ts.Err()\n}\n",
        ),
    ]
}

/// (a) A nearer method in one build.
#[test]
fn a_nearer_method_in_one_build_keeps_the_answer() {
    let files = nearer(TYPES.1, "Client");
    let built = vetted(&with(&[Q], &files), &["", "direct"]);
    all(
        &built,
        &[
            ("a/direct.go", "c.Ping().Err()", P),
            ("a/local.go", "s.Err()", X),
        ],
    );
    let on_mid = TYPES.1.replace(
        "type Client struct{ *q.Base }",
        "type Client struct{ Mid }\n\ntype Mid struct{ *q.Base }",
    );
    let files = nearer(&on_mid, "Mid");
    let built = vetted(&with(&[Q], &files), &["", "direct"]);
    all(&built, &[("a/direct.go", "c.Ping().Err()", P)]);
}

/// (b) A nearer method, or a field, that only a test declares.
#[test]
fn a_nearer_selector_in_a_test_keeps_the_answer() {
    let more = [
        file(
            "a/z_test.go",
            "func (*Client) Ping() *Other { return nil }\n",
        ),
        file("a/direct.go", "func Direct(c *Client) { c.Ping().Err() }\n"),
        file(
            "a/local.go",
            "func Local(c *Client) {\n\ts := c.Ping()\n\ts.Err()\n}\n",
        ),
    ];
    let built = vetted(&with(&[Q, TYPES], &more), &[""]);
    all(
        &built,
        &[
            ("a/direct.go", "c.Ping().Err()", P),
            ("a/local.go", "s.Err()", X),
        ],
    );

    // The result type has `Err` by an embed, and a test file of its package declares one on it.
    let q = (
        "q/q.go",
        "package q\n\ntype Inner struct{}\n\nfunc (*Inner) Err() error { return nil }\n\n\
         type Res struct{ Inner }\n\ntype Base struct{}\n\n\
         func (*Base) Ping() *Res { return nil }\n",
    );
    let test = (
        "q/z_test.go",
        "package q\n\nfunc (*Res) Err() error { return nil }\n",
    );
    let more = [file(
        "a/direct.go",
        "func Direct(c *Client) { c.Ping().Err() }\n",
    )];
    let built = vetted(&with(&[q, test, TYPES], &more), &[""]);
    all(&built, &[("a/direct.go", "c.Ping().Err()", P)]);

    // A field `Ping` in an embed that only the test build of its struct declares.
    let types = TYPES.1.replace(
        "type Client struct{ *q.Base }",
        "type Client struct {\n\tMid\n\tBranch\n}\n\ntype Branch struct{ *q.Base }",
    );
    let more = [
        (
            "a/mid.go",
            "//go:build !shadow\n\npackage a\n\ntype Mid struct{}\n".to_string(),
        ),
        (
            "a/mid_test.go",
            "//go:build shadow\n\npackage a\n\ntype Mid struct{ Ping func() *Other }\n".to_string(),
        ),
        file("a/direct.go", "func Direct(c *Client) { c.Ping().Err() }\n"),
    ];
    let types_file = ("a/types.go", types.as_str());
    let built = vetted(&with(&[Q, types_file], &more), &["", "shadow"]);
    all(&built, &[("a/direct.go", "c.Ping().Err()", P)]);
}

/// The result type of `Base.Ping` is `Result`; the files of `q` say what `Result` is.
fn result_name(q_files: &[(&'static str, String)], tags: &[&str]) -> Program {
    let alias = (
        "q/result.go",
        "package q\n\ntype Result = Choice\n".to_string(),
    );
    let mut files = q_files.to_vec();
    files.push(alias);
    tagged_result_name(TYPES, &files, tags)
}

fn tagged_result_name(
    types: (&str, &str),
    q_files: &[(&'static str, String)],
    tags: &[&str],
) -> Program {
    let q = (
        "q/q.go",
        "package q\n\ntype Base struct{}\n\nfunc (*Base) Ping() *Result { return nil }\n",
    );
    let more = [
        bare("a/direct.go", "func Direct(c *Client) { c.Ping().Err() }\n"),
        bare(
            "a/local.go",
            "func Local(c *Client) {\n\ts := c.Ping()\n\ts.Err()\n}\n",
        ),
    ];
    let mut files = with(&[q, types], &more);
    files.extend(
        q_files
            .iter()
            .map(|(path, source)| (*path, source.as_str())),
    );
    vetted(&files, tags)
}

fn item(tag: &str, name: &str, fields: &str) -> String {
    let constraint = match tag {
        "" => String::new(),
        tag => format!("//go:build {tag}\n\n"),
    };
    format!(
        "{constraint}package q\n\ntype {name} struct{{{fields}}}\n\n\
         func (*{name}) Err() error {{ return nil }}\n"
    )
}

/// (c) A result name that means another type in another build.
#[test]
fn a_result_name_that_changes_with_the_build_keeps_the_answer() {
    let unchanged = [
        ("a/direct.go", "c.Ping().Err()", M),
        ("a/local.go", "s.Err()", X),
    ];
    let types = [
        ("q/item.go", item("", "Item", "")),
        ("q/zed.go", item("", "Zed", "")),
    ];
    let noflip = "//go:build !flip\n\npackage q\n\ntype Choice = Item\n";
    let flip = "//go:build flip\n\npackage q\n\ntype Choice = Zed\n";
    let mut files = types.to_vec();
    files.push(("q/noflip.go", noflip.to_string()));
    files.push(("q/flip.go", flip.to_string()));
    all(&result_name(&files, &["", "flip"]), &unchanged);

    // `Zed` and `Choice` are of `m/r`, which one build of `q` imports with a dot.
    let plain = "//go:build !flip\n\npackage q\n\ntype Result = Item\n";
    let dot = "//go:build flip\n\npackage q\n\nimport . \"example/r\"\n\ntype Result = Choice\n";
    let r = "package r\n\ntype Zed struct{}\n\nfunc (*Zed) Err() error { return nil }\n\n\
             type Choice = Zed\n";
    let files = vec![
        ("q/item.go", item("", "Item", "")),
        ("q/noflip.go", plain.to_string()),
        ("q/flip.go", dot.to_string()),
        ("r/r.go", r.to_string()),
    ];
    all(
        &tagged_result_name(TYPES, &files, &["", "flip"]),
        &unchanged,
    );

    // `Item` is declared once per tag, and nothing else has `Err`.
    let files = vec![
        (
            "q/choice.go",
            "package q\n\ntype Choice = Item\n".to_string(),
        ),
        ("q/noflip.go", item("!flip", "Item", "")),
        ("q/flip.go", item("flip", "Item", " n int ")),
    ];
    let alias = (
        "q/result.go",
        "package q\n\ntype Result = Choice\n".to_string(),
    );
    let mut files = files.to_vec();
    files.push(alias);
    let client = "package a\n\nimport \"example/q\"\n\ntype Client struct{ *q.Base }\n";
    all(
        &tagged_result_name(("a/types.go", client), &files, &["", "flip"]),
        &[
            (
                "a/direct.go",
                "c.Ping().Err()",
                Is::Possible(&["Item q/flip.go", "Item q/noflip.go"]),
            ),
            ("a/local.go", "s.Err()", X),
        ],
    );
}

/// Red, beside (c): the same names without a tag name one type.
#[test]
fn a_result_name_that_is_one_type_in_every_build_is_certain() {
    let files = vec![
        (
            "q/choice.go",
            "package q\n\ntype Choice = Item\n".to_string(),
        ),
        ("q/item.go", item("", "Item", "")),
    ];
    let built = result_name(&files, &[""]);
    all(
        &built,
        &[
            (
                "a/direct.go",
                "c.Ping().Err()",
                Is::Direct("Item q/item.go"),
            ),
            ("a/local.go", "s.Err()", Is::Direct("Item q/item.go")),
        ],
    );
}

/// (d) An embed that means another type in another build.
#[test]
fn an_embed_that_changes_with_the_build_keeps_the_answer() {
    let r = (
        "r/r.go",
        "//go:build flip\n\npackage r\n\ntype Out struct{}\n\n\
         func (*Out) Err() error { return nil }\n\ntype Base struct{}\n\n\
         func (*Base) Ping() *Out { return nil }\n",
    );
    let doc = ("r/doc.go", "package r\n\ntype Anchor struct{}\n");
    let types = TYPES.1.replace(
        "import \"example/q\"\n\ntype Client struct{ *q.Base }",
        "import . \"example/r\"\n\nvar _ Anchor\n\ntype Client struct{ Base }",
    );
    let more = [
        (
            "a/noflip.go",
            "//go:build !flip\n\npackage a\n\nimport \"example/q\"\n\ntype Base struct{ *q.Base }\n"
                .to_string(),
        ),
        file("a/direct.go", "func Direct(c *Client) { c.Ping().Err() }\n"),
    ];
    let built = vetted(
        &with(&[Q, r, doc, ("a/types.go", types.as_str())], &more),
        &["", "flip"],
    );
    all(&built, &[("a/direct.go", "c.Ping().Err()", P)]);

    // An alias of two types, declared in `a` and in `q`.
    let second = (
        "q/second.go",
        "package q\n\ntype Second struct{}\n\nfunc (*Second) Ping() *Zed { return nil }\n",
    );
    let base = [Q, Q_ZED, second];
    let types = TYPES.1.replace(
        "import \"example/q\"\n\ntype Client struct{ *q.Base }",
        "type Client struct{ *Embed }",
    );
    let alias = |tag: &str, to: &str| {
        format!("//go:build {tag}\n\npackage a\n\nimport \"example/q\"\n\ntype Embed = q.{to}\n")
    };
    let more = [
        ("a/noflip.go", alias("!flip", "Base")),
        ("a/flip.go", alias("flip", "Second")),
        file("a/direct.go", "func Direct(c *Client) { c.Ping().Err() }\n"),
    ];
    let built = vetted(
        &with(
            &[&base[..], &[("a/types.go", types.as_str())]].concat(),
            &more,
        ),
        &["", "flip"],
    );
    all(&built, &[("a/direct.go", "c.Ping().Err()", P)]);
    let types = TYPES.1.replace(
        "type Client struct{ *q.Base }",
        "type Client struct{ *q.Embed }",
    );
    let alias =
        |tag: &str, to: &str| format!("//go:build {tag}\n\npackage q\n\ntype Embed = {to}\n");
    let more = [
        ("q/noflip.go", alias("!flip", "Base")),
        ("q/flip.go", alias("flip", "Second")),
        file("a/direct.go", "func Direct(c *Client) { c.Ping().Err() }\n"),
    ];
    let built = vetted(
        &with(
            &[&base[..], &[("a/types.go", types.as_str())]].concat(),
            &more,
        ),
        &["", "flip"],
    );
    all(&built, &[("a/direct.go", "c.Ping().Err()", P)]);
}

/// (e) A type in the middle, or at the start, that means another type in another build.
#[test]
fn a_type_on_the_way_that_changes_with_the_build_keeps_the_answer() {
    let q = (
        "q/q.go",
        "package q\n\ntype Status struct{}\n\nfunc (*Status) Err() error { return nil }\n\n\
         type Result = Choice\n\ntype Base struct{}\n\nfunc (*Base) Mk() *Result { return nil }\n",
    );
    let of =
        |tag: &str, name: &str| format!("//go:build {tag}\n\npackage q\n\ntype Choice = {name}\n");
    let type_go = |name: &str| {
        format!(
            "package q\n\ntype {name} struct{{}}\n\nfunc (*{name}) Go() *Status {{ return nil }}\n"
        )
    };
    let more = [
        ("q/noflip.go", of("!flip", "Item")),
        ("q/flip.go", of("flip", "Zed")),
        ("q/item.go", type_go("Item")),
        ("q/zed.go", type_go("Zed")),
        file(
            "a/direct.go",
            "func Direct(c *Client) { c.Mk().Go().Err() }\n",
        ),
        file(
            "a/start.go",
            "import \"example/q\"\n\nfunc Start(c *q.Result) { c.Go().Err() }\n",
        ),
    ];
    let built = vetted(&with(&[q, TYPES], &more), &["", "flip"]);
    all(
        &built,
        &[
            ("a/direct.go", "c.Mk().Go().Err()", P),
            ("a/start.go", "c.Go().Err()", P),
        ],
    );
}

/// (f) Array lengths of another package make another method set.
#[test]
fn an_interface_result_with_array_lengths_keeps_the_answer() {
    let q = (
        "q/q.go",
        "package q\n\nconst Size = 4\n\ntype Hasher interface {\n\tHash() [Size]byte\n\t\
         Put([Size]byte)\n}\n\ntype Right struct{}\n\n\
         func (Right) Hash() [Size]byte { return [Size]byte{} }\n\
         func (Right) Put([Size]byte)   {}\n\ntype Base struct{}\n\n\
         func (*Base) Mk() Hasher { return Right{} }\n",
    );
    let r = (
        "r/r.go",
        "package r\n\nconst Size = 8\n\ntype Wrong struct{}\n\n\
         func (Wrong) Hash() [Size]byte { return [Size]byte{} }\n\
         func (Wrong) Put([Size]byte)   {}\n",
    );
    let more = [file(
        "a/direct.go",
        "func Direct(c *Client) { c.Mk().Hash() }\n",
    )];
    let built = vetted(&with(&[q, r, TYPES], &more), &[""]);
    all(&built, &[("a/direct.go", "c.Mk().Hash()", M)]);
}

/// (g) An interface that cannot be read whole, repaired by #1316.
#[test]
fn an_interface_result_that_is_not_whole_keeps_the_answer() {
    let q = (
        "q/q.go",
        "package q\n\ntype Info interface {\n\tHidden\n\tMeta()\n}\n\n\
         type More interface{ Extra() }\n\ntype Good struct{}\n\nfunc (Good) Meta()  {}\n\
         func (Good) Extra() {}\n\nvar _ Info = Good{}\n\ntype Base struct{}\n\n\
         func (*Base) Open() Info { return nil }\n",
    );
    let special = (
        "q/special.go",
        "//go:build special\n\npackage q\n\ntype Hidden interface{}\n",
    );
    let other = (
        "q/other.go",
        "//go:build !special\n\npackage q\n\ntype Hidden = More\n\ntype Decoy struct{}\n\n\
         func (Decoy) Meta() {}\n",
    );
    let more = [
        file(
            "a/direct.go",
            "func Direct(c *Client) { c.Open().Meta() }\n",
        ),
        file(
            "a/local.go",
            "func Local(c *Client) {\n\ti := c.Open()\n\ti.Meta()\n}\n",
        ),
        file(
            "a/field.go",
            "import \"example/q\"\n\ntype S struct{ i q.Info }\n\n\
             func Field(s *S) {\n\tt := s.i\n\tt.Meta()\n}\n",
        ),
        file(
            "a/written.go",
            "import \"example/q\"\n\nfunc Written(i q.Info) { i.Meta() }\n",
        ),
    ];
    for with_tag in [true, false] {
        let mut base = vec![q, other, TYPES];
        let tags: &[&str] = if with_tag {
            base.push(special);
            &["", "special"]
        } else {
            &[""]
        };
        let built = vetted(&with(&base, &more), tags);
        // The written interface keeps both, an older fault (#1299); without the other tag it
        // already refuses.
        let written = if with_tag {
            Is::Iface(&["Decoy q/other.go", "Good q/q.go"])
        } else {
            X
        };
        all(
            &built,
            &[
                ("a/direct.go", "c.Open().Meta()", M),
                ("a/local.go", "i.Meta()", X),
                ("a/field.go", "t.Meta()", M),
                ("a/written.go", "i.Meta()", written),
            ],
        );
    }
}

/// (h) A function that only an ignored file declares, `_ignored.go`, does not exist for Go.
#[test]
fn a_function_in_an_ignored_file_declares_nothing() {
    let q = (
        "q/q.go",
        "package q\n\ntype Base struct{}\n\ntype Wrong struct{}\n\n\
         func (Base) Make() Wrong { return Wrong{} }\n\
         func (Wrong) End() string { return \"\" }\n",
    );
    let more = [
        bare(
            "a/types.go",
            "import \"example/q\"\n\ntype Client struct{ q.Base }\n\ntype Actual struct{}\n\n\
             var New = func() Actual { return Actual{} }\n\n\
             func (Actual) Make() Right { return Right{} }\n\n\
             func NewClient() Client { return Client{} }\n",
        ),
        bare("a/_ignored.go", "func New() Client { return Client{} }\n"),
        bare(
            "a/use.go",
            "type Right struct{}\n\nfunc (Right) End() string { return \"\" }\n\n\
             func Use() {\n\tc := New()\n\tc.Make().End()\n}\n\n\
             func Red() {\n\td := NewClient()\n\td.Make().End()\n}\n",
        ),
    ];
    let built = vetted(&with(&[q], &more), &[""]);
    all(
        &built,
        &[
            (
                "a/use.go",
                "c.Make().End()",
                Is::Possible(&["Right a/use.go"]),
            ),
            // Red: an ordinary constructor.
            ("a/use.go", "d.Make().End()", Is::Direct("Wrong q/q.go")),
        ],
    );
}

/// (i) A method that only an ignored file declares, `r/_ignored.go`, is no supplier.
fn ignored_supplier(ignored: &str) -> Program {
    let q = (
        "q/q.go",
        "package q\n\ntype Info interface {\n\tMeta()\n\tAccept(error)\n}\n\n\
         type Good struct{}\n\nfunc (Good) Meta()        {}\nfunc (Good) Accept(error) {}\n\n\
         var _ Info = Good{}\n\ntype Base struct{}\n\nfunc (*Base) Open() Info { return nil }\n",
    );
    let r = (
        "r/r.go",
        "package r\n\ntype Decoy struct{}\n\nfunc (Decoy) Meta() {}\n",
    );
    let more = [
        ("r/_ignored.go", format!("package r\n\n{ignored}")),
        file(
            "a/direct.go",
            "func Direct(c *Client) { c.Open().Meta() }\n",
        ),
        file(
            "a/local.go",
            "func Local(c *Client) {\n\tx := c.Open()\n\tx.Meta()\n}\n",
        ),
        file(
            "a/field.go",
            "import \"example/q\"\n\ntype S struct{ i q.Info }\n\n\
             func Field(s *S) {\n\tt := s.i\n\tt.Meta()\n}\n",
        ),
        file(
            "a/written.go",
            "import \"example/q\"\n\nfunc Written(i q.Info) { i.Meta() }\n",
        ),
    ];
    vetted(&with(&[q, r, TYPES], &more), &[""])
}

#[test]
fn a_method_in_an_ignored_file_supplies_no_interface() {
    const GOOD: &[&str] = &["Good q/q.go"];
    let cases: &[(&str, &str, Is)] = &[
        ("a/direct.go", "c.Open().Meta()", Is::Iface(GOOD)),
        ("a/local.go", "x.Meta()", Is::Iface(GOOD)),
        ("a/field.go", "t.Meta()", Is::Iface(GOOD)),
        ("a/written.go", "i.Meta()", Is::Iface(GOOD)),
    ];
    all(&ignored_supplier("func (Decoy) Accept(error) {}\n"), cases);
    // The same when the ignored file has a type with both methods and one that embeds it.
    let full = "type Full struct{}\n\nfunc (Full) Meta()        {}\n\
                func (Full) Accept(error) {}\n\ntype Deep struct{ Full }\n";
    all(&ignored_supplier(full), cases);
}

/// (k) Known limit, not repaired here (#1299): the joint check of builds stops at eight tags.
/// `Decoy` has `Meta` only under eight tags and `Accept(int)` only under others, so no build
/// makes it an implementer; with a ninth tag prism cannot tell and keeps it certain.
fn split_builds(accept_tags: &str) -> Program {
    let q = (
        "q/q.go",
        "package q\n\ntype Info interface {\n\tMeta()\n\tAccept(int)\n}\n\n\
         type Good struct{}\n\nfunc (Good) Meta()      {}\nfunc (Good) Accept(int) {}\n\n\
         type Decoy struct{}\n\ntype Base struct{}\n\nfunc (*Base) Open() Info { return Good{} }\n",
    );
    let meta = (
        "q/meta.go",
        "//go:build a1 && a2 && a3 && a4 && a5 && a6 && a7 && a8\n\npackage q\n\n\
         func (Decoy) Meta() {}\n",
    );
    let accept =
        format!("//go:build {accept_tags}\n\npackage q\n\nfunc (Decoy) Accept(int) {{}}\n");
    let more = [file(
        "a/direct.go",
        "func Direct(c *Client) { c.Open().Meta() }\n",
    )];
    let accept = ("q/accept.go", accept.as_str());
    vetted(&with(&[q, meta, accept, TYPES], &more), &[""])
}

#[test]
fn the_known_limit_of_eight_tags_is_pinned() {
    all(
        &split_builds("!a1 && a9"),
        &[(
            "a/direct.go",
            "c.Open().Meta()",
            Is::Iface(&["Decoy q/meta.go", "Good q/q.go"]),
        )],
    );
    all(
        &split_builds("!a1"),
        &[(
            "a/direct.go",
            "c.Open().Meta()",
            Is::Iface(&["Good q/q.go"]),
        )],
    );
}
