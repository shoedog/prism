//! Text-level function-pointer, dispatch-table and struct-field assignment scans (call graph levels 1, 2 and 4).

use std::collections::BTreeSet;

/// Scan the function-source prefix before a call for exactly one assignment of
/// the form `var_name = func_name`, where `func_name` is a known function.
/// Any second assignment or non-function RHS fails closed.
///
/// Used by call graph Level 1 to resolve local function pointer variables.
pub fn resolve_fptr_assignment(
    func_source: &str,
    var_name: &str,
    known_fns: &BTreeSet<String>,
) -> Option<String> {
    let mut resolved = None;
    let mut saw_assignment = false;
    for line in func_source.lines() {
        let trimmed = line.trim();
        // Match: var_name = identifier  (with optional trailing semicolon/comma)
        // Also match initialization: type (*var_name)(...) = identifier;
        //   and typedef:  callback_fn var_name = identifier;

        // Strategy: find `var_name` followed by `=` (but not `==`), then extract RHS identifier
        if let Some(eq_pos) = find_assignment_eq(trimmed) {
            let lhs = trimmed[..eq_pos].trim().trim_end_matches(':').trim();
            let rhs = trimmed[eq_pos + 1..].trim().trim_end_matches(';').trim();

            // Check if LHS contains var_name as the assigned variable
            // Handles: `var_name =`, `type var_name =`, `type (*var_name)(args) =`
            let lhs_has_var = lhs == var_name
                || lhs.ends_with(&format!(" {}", var_name))
                || lhs.ends_with(&format!("*{}", var_name))
                || lhs.contains(&format!("(*{})", var_name))
                || lhs.contains(&format!(" {} ", var_name));

            if !lhs_has_var {
                continue;
            }

            if saw_assignment {
                return None;
            }
            saw_assignment = true;

            // RHS should be a plain identifier (possibly with & prefix for address-of)
            let rhs_name = rhs.trim_start_matches('&');
            if !rhs_name.is_empty()
                && rhs_name.chars().all(|c| c.is_alphanumeric() || c == '_')
                && known_fns.contains(rhs_name)
            {
                resolved = Some(rhs_name.to_string());
            } else {
                return None;
            }
        }
    }
    resolved
}

/// The table a subscripted callee reads: the text before its first `[`, without the `(` and
/// `*` around it, when that is a name or a member path (`t`, `p->ops`, `s.ops`, `C::t`).
pub(crate) fn dispatch_table_name(callee: &str) -> Option<&str> {
    let (before, _) = callee.split_once('[')?;
    let name = before
        .trim_start_matches(|c: char| c == '(' || c == '*' || c.is_whitespace())
        .trim_end();
    let path = name.replace("->", ".").replace("::", ".");
    path.split('.')
        .all(|part| !part.is_empty() && part.chars().all(ident_char))
        .then_some(name)
}

fn ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The known functions named in the braced initializers given to `array_name`, in order:
///   `type array_name[] = { func_a, func_b };`
///   `type (*array_name[])(args) = { .. };`
///   `array_name = (type[]){ .. };`
/// The name is compared as a whole name, and each search ends at the initializer's closing
/// brace. `source` is C or C++ with its comments and literals blanked
/// ([`ParsedFile::source_without_comments_and_literals`]).
///
/// Used by call graph Level 2 to resolve dispatch table calls.
pub fn resolve_array_dispatch(
    source: &str,
    array_name: &str,
    known_fns: &BTreeSet<String>,
) -> Vec<String> {
    let mut targets = Vec::new();
    let mut from = 0;
    while let Some(found) = source[from..].find(array_name) {
        let at = from + found;
        from = at + array_name.len();
        if let Some(init) = initializer_of(source, at, array_name.len()) {
            from = init.end;
            for line in source[init].lines() {
                extract_fn_names_from_init(line.trim(), known_fns, &mut targets);
            }
        }
    }
    targets
}

/// The byte span of the braced initializer given to the name at `at`, or `None` when the text
/// there is not that name alone, declared or assigned with an initializer. The name, a `[`
/// and the `=` share a line; the `{` may follow on a later one.
fn initializer_of(source: &str, at: usize, len: usize) -> Option<std::ops::Range<usize>> {
    let line_start = source[..at].rfind('\n').map_or(0, |i| i + 1);
    let after = at + len;
    let line_end = source[after..]
        .find('\n')
        .map_or(source.len(), |i| after + i);
    let before = &source[line_start..at];
    let rest = &source[after..line_end];
    // Whole name: no part of a longer identifier, and not a member of something else.
    if before.ends_with(ident_char)
        || before.trim_end().ends_with('.')
        || before.trim_end().ends_with("->")
        || !rest.trim_start().starts_with(['[', '='])
        || !source[line_start..line_end].contains('[')
    {
        return None;
    }

    // The `=` that follows the declarator: brackets, a parameter list, attributes.
    let mut depth = 0usize;
    let mut equals = None;
    for (i, c) in rest.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' if depth > 0 => depth -= 1,
            // The close of the declarator's own parentheses, as in `(*t[])(int)`.
            ')' if before.contains("(*") => {}
            '=' if depth == 0 => {
                equals = Some(i);
                break;
            }
            ')' | ']' | ';' | ',' | '{' | '}' if depth == 0 => return None,
            _ => {}
        }
    }
    let equals = after + equals?;
    let compound = source[..equals].ends_with(|c| "!<>+-*/%&|^".contains(c));
    if compound || source[equals + 1..].starts_with('=') {
        return None;
    }

    // Only a cast, `new T[n]` or preprocessor lines stand between the `=` and the `{`.
    let open = equals + 1 + source[equals + 1..].find(['{', ';'])?;
    let prefix: String = source[equals + 1..open]
        .lines()
        .map(|line| line.trim().trim_end_matches('\\'))
        .filter(|line| !line.starts_with('#'))
        .collect::<Vec<_>>()
        .join(" ");
    let prefix = prefix.trim();
    if !source[open..].starts_with('{')
        || !(prefix.is_empty() || prefix.starts_with("new ") || is_one_group(prefix))
    {
        return None;
    }

    let mut braces = 0usize;
    for (i, c) in source[open..].char_indices() {
        match c {
            '{' => braces += 1,
            '}' => {
                braces -= 1;
                if braces == 0 {
                    return Some(open..open + i + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// Whether `text` is one parenthesized group, the shape of a cast.
fn is_one_group(text: &str) -> bool {
    let mut depth = 0i32;
    for (i, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth <= 0 {
            return c == ')' && i + 1 == text.len();
        }
    }
    false
}

impl crate::ast::ParsedFile {
    /// The source with every comment and string or character literal replaced by spaces,
    /// line breaks kept, so that a text scan reads code only at unchanged offsets.
    pub(crate) fn source_without_comments_and_literals(&self) -> String {
        let mut code = self.source.clone().into_bytes();
        let mut cursor = self.tree.walk();
        loop {
            let node = cursor.node();
            let blank = self.language.is_comment_or_string_node(node.kind());
            if blank {
                for byte in &mut code[node.byte_range()] {
                    if *byte != b'\n' {
                        *byte = b' ';
                    }
                }
            }
            if !blank && cursor.goto_first_child() {
                continue;
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    return String::from_utf8_lossy(&code).into_owned();
                }
            }
        }
    }
}

/// Extract known function names from an initializer fragment like `{func_a, func_b, .field = func_c}`.
fn extract_fn_names_from_init(text: &str, known_fns: &BTreeSet<String>, out: &mut Vec<String>) {
    // Split on commas and braces, then check each token
    for token in text.split(|c: char| c == ',' || c == '{' || c == '}' || c == '(' || c == ')') {
        let token = token.trim();
        // Handle designated initializers: `.field = func_name`
        let ident = if let Some(eq_pos) = token.find('=') {
            let rhs = token[eq_pos + 1..].trim();
            // Skip ==
            if token.as_bytes().get(eq_pos + 1) == Some(&b'=') {
                continue;
            }
            rhs
        } else {
            token
        };
        let ident = ident.trim_start_matches('&');
        if !ident.is_empty()
            && ident.chars().all(|c| c.is_alphanumeric() || c == '_')
            && known_fns.contains(ident)
            && !out.contains(&ident.to_string())
        {
            out.push(ident.to_string());
        }
    }
}

/// Find the position of an assignment `=` in a trimmed line, skipping `==`, `!=`, `<=`, `>=`.
/// Returns `None` if no plain assignment is found.
pub fn find_assignment_eq(trimmed: &str) -> Option<usize> {
    if let Some(eq_pos) = trimmed.find('=') {
        // Skip ==
        if eq_pos + 1 < trimmed.len() {
            if trimmed.as_bytes().get(eq_pos + 1) == Some(&b'=') {
                return None;
            }
        }
        // Skip !=, <=, >=
        if eq_pos > 0 {
            let before = trimmed.as_bytes().get(eq_pos - 1);
            if before == Some(&b'!') || before == Some(&b'<') || before == Some(&b'>') {
                return None;
            }
        }
        Some(eq_pos)
    } else {
        None
    }
}

/// The legacy per-line, per-field matcher — extracted verbatim from
/// resolve_struct_field_assignment so the Level-4 index (call_graph) and the
/// legacy oracle share ONE core. Quirks (arrow-anywhere priority,
/// prefix-consumption, single-= anchor, RHS stop set, &-strip) are pinned by
/// the level4_legacy_* tests and are CONTRACT until retired by a separate
/// measured change.
pub(crate) fn line_field_targets(
    trimmed: &str,
    field_name: &str,
    known_fns: &BTreeSet<String>,
    targets: &mut BTreeSet<String>,
) {
    let arrow_pattern = format!("->{}", field_name);
    let dot_pattern = format!(".{}", field_name);
    let mut search_from = 0usize;
    while search_from < trimmed.len() {
        let field_pos = trimmed[search_from..]
            .find(&arrow_pattern)
            .map(|p| (p + search_from, arrow_pattern.len()))
            .or_else(|| {
                trimmed[search_from..]
                    .find(&dot_pattern)
                    .map(|p| (p + search_from, dot_pattern.len()))
            });
        let (pos, pat_len) = match field_pos {
            Some(v) => v,
            None => break,
        };
        let after_field = pos + pat_len;
        search_from = after_field;
        let rest = trimmed[after_field..].trim_start();
        if !rest.starts_with('=') || rest.starts_with("==") {
            continue;
        }
        let rhs = rest[1..].trim();
        let rhs_end = rhs
            .find(|c: char| c == ';' || c == ',' || c == '}' || c == ')' || c.is_whitespace())
            .unwrap_or(rhs.len());
        let rhs_token = rhs[..rhs_end].trim().trim_start_matches('&');
        if !rhs_token.is_empty()
            && rhs_token.chars().all(|c| c.is_alphanumeric() || c == '_')
            && known_fns.contains(rhs_token)
        {
            targets.insert(rhs_token.to_string());
        }
    }
}

/// Every maximal identifier immediately preceded by `->` or `.` on the line,
/// under the PINNED predicate: char::is_alphanumeric(c) || c == '_' — the same
/// Unicode-aware class the Level-4 call-site filter applies to callee names —
/// scanned over RAW source, including comments and strings (legacy semantics).
///
/// Completeness: a field can only produce a target when the accessor occurrence
/// is followed (after optional whitespace) by `=`, which terminates the
/// identifier run. Prefix occurrences (`->cbx` when querying `cb`) produce no
/// targets; the legacy core retains their consumption side-effects.
#[cfg(test)]
pub(crate) fn candidate_fields_on_line(trimmed: &str) -> BTreeSet<String> {
    fn ident_char(c: char) -> bool {
        c.is_alphanumeric() || c == '_'
    }

    let mut out = BTreeSet::new();
    let mut rest = trimmed;
    loop {
        let arrow = rest.find("->");
        let dot = rest.find('.');
        let (pos, len) = match (arrow, dot) {
            (Some(a), Some(d)) if a <= d => (a, 2),
            (Some(a), None) => (a, 2),
            (_, Some(d)) => (d, 1),
            (None, None) => break,
        };
        let after = &rest[pos + len..];
        let end = after.find(|c: char| !ident_char(c)).unwrap_or(after.len());
        if end > 0 {
            out.insert(after[..end].to_string());
            rest = &after[end..];
        } else {
            rest = after;
        }
    }
    out
}

/// Scan source text for struct field assignments that assign a known function
/// to a field with the given name.
/// Post-S1 this is the differential-test oracle; production Level-4 resolution
/// uses the inverted index in call_graph.rs.
///
/// Matches patterns:
///   `anything->field_name = known_func;`
///   `anything.field_name = known_func;`
///   `.field_name = known_func` (designated initializer)
///
/// Returns all unique known function names found assigned to this field.
pub fn resolve_struct_field_assignment(
    source: &str,
    field_name: &str,
    known_fns: &BTreeSet<String>,
) -> Vec<String> {
    let mut targets = BTreeSet::new();
    let arrow_pattern = format!("->{}", field_name);
    let dot_pattern = format!(".{}", field_name);
    for line in source.lines() {
        let trimmed = line.trim();
        if !(trimmed.contains(&arrow_pattern) || trimmed.contains(&dot_pattern)) {
            continue;
        }
        line_field_targets(trimmed, field_name, known_fns, &mut targets);
    }
    targets.into_iter().collect()
}
