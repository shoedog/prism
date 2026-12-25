//! Python call and signature shape for constructor-only fixed-slot binding.

use crate::ast::{ParsedFile, PythonArgument};
use crate::call_graph::CallSite;
use crate::cpg::go_returns::source_call;
use std::collections::BTreeSet;
use tree_sitter::Node;
use unicode_normalization::UnicodeNormalization;

pub(super) struct Actuals<'tree> {
    pub(super) prefix: Vec<Node<'tree>>,
    positional_count: usize,
    star: bool,
    double_star: bool,
    keywords: BTreeSet<String>,
}

impl<'tree> Actuals<'tree> {
    pub(super) fn read(parsed: &'tree ParsedFile, site: &CallSite) -> Option<Self> {
        let call = source_call(parsed, site)?;
        let args = call.child_by_field_name("arguments")?;
        if args.kind() != "argument_list" {
            return None;
        }
        let mut actuals = Self {
            prefix: Vec::new(),
            positional_count: 0,
            star: false,
            double_star: false,
            keywords: BTreeSet::new(),
        };
        let mut cursor = args.walk();
        for node in args
            .named_children(&mut cursor)
            .filter(|node| !node.is_extra())
        {
            match parsed.python_argument_class(&node.byte_range()) {
                PythonArgument::Expression => {
                    actuals.positional_count += 1;
                    if !actuals.star {
                        actuals.prefix.push(node);
                    }
                }
                PythonArgument::Star => actuals.star = true,
                PythonArgument::NoSlot if node.kind() == "dictionary_splat" => {
                    actuals.double_star = true;
                }
                PythonArgument::NoSlot => {
                    let name = identifier(parsed, node.child_by_field_name("name")?)?;
                    if !actuals.keywords.insert(name) {
                        return None;
                    }
                }
            }
        }
        (!actuals.prefix.is_empty()).then_some(actuals)
    }
}

pub(super) struct Formal<'tree> {
    pub(super) name: Node<'tree>,
    keyword: String,
    required: bool,
}

pub(super) struct Signature<'tree> {
    pub(super) fixed: Vec<Formal<'tree>>,
    positional_only: usize,
    keyword_only: Vec<Formal<'tree>>,
    rest: bool,
    kw_rest: bool,
}

impl<'tree> Signature<'tree> {
    pub(super) fn read(parsed: &ParsedFile, function: Node<'tree>) -> Option<Self> {
        let params = function.child_by_field_name("parameters")?;
        if params.has_error() {
            return None;
        }
        let mut signature = Self {
            fixed: Vec::new(),
            positional_only: 0,
            keyword_only: Vec::new(),
            rest: false,
            kw_rest: false,
        };
        let mut seen = BTreeSet::new();
        let mut keyword_only = false;
        let mut cursor = params.walk();
        for parameter in params
            .named_children(&mut cursor)
            .filter(|node| !node.is_extra())
        {
            let pattern = match parameter.kind() {
                "positional_separator" => {
                    signature.positional_only = signature.fixed.len();
                    continue;
                }
                "keyword_separator" => {
                    keyword_only = true;
                    continue;
                }
                "typed_parameter" => parameter.named_child(0)?,
                "default_parameter" | "typed_default_parameter" => {
                    parameter.child_by_field_name("name")?
                }
                _ => parameter,
            };
            let kind = pattern.kind();
            let name = match kind {
                "list_splat_pattern" | "dictionary_splat_pattern" => pattern.named_child(0)?,
                _ => pattern,
            };
            let keyword = identifier(parsed, name)?;
            if !seen.insert(keyword.clone()) {
                return None;
            }
            match kind {
                "list_splat_pattern" => {
                    signature.rest = true;
                    keyword_only = true;
                }
                "dictionary_splat_pattern" => signature.kw_rest = true,
                _ => {
                    let formal = Formal {
                        name,
                        keyword,
                        required: parameter.child_by_field_name("value").is_none(),
                    };
                    if keyword_only {
                        signature.keyword_only.push(formal);
                    } else {
                        signature.fixed.push(formal);
                    }
                }
            }
        }
        // The allocated instance itself must have an ordinary first positional slot.
        (!signature.fixed.is_empty()).then_some(signature)
    }

    /// An expansion may still fail at runtime. Reject syntactically certain binding
    /// errors while keeping the fixed prefix whose ordinals do not depend on it.
    pub(super) fn accepts(&self, actuals: &Actuals<'_>) -> bool {
        let positional = 1 + actuals.positional_count;
        if positional > self.fixed.len() && !self.rest {
            return false;
        }
        let (only, either) = self.fixed.split_at(self.positional_only);
        let private = |name: &str| name.starts_with("__") && !name.ends_with("__");
        if !actuals.keywords.is_empty()
            && (actuals.keywords.iter().any(|name| private(name))
                || either
                    .iter()
                    .chain(&self.keyword_only)
                    .any(|formal| private(&formal.keyword)))
        {
            return false;
        }
        let assigned = positional.saturating_sub(only.len()).min(either.len());
        let (assigned_by_position, remaining) = either.split_at(assigned);
        let available_keywords = remaining.iter().chain(&self.keyword_only);
        let has_unknown_keyword = actuals.keywords.iter().any(|name| {
            !self.kw_rest
                && !available_keywords
                    .clone()
                    .any(|formal| formal.keyword == *name)
        });
        let has_duplicate = assigned_by_position
            .iter()
            .any(|formal| actuals.keywords.contains(&formal.keyword));
        let missing_positional =
            !actuals.star && only.iter().skip(positional).any(|formal| formal.required);
        let required_keyword_missing = |formal: &Formal<'_>| {
            formal.required && !actuals.double_star && !actuals.keywords.contains(&formal.keyword)
        };
        let missing_keyword = self.keyword_only.iter().any(required_keyword_missing)
            || (!actuals.star && remaining.iter().any(required_keyword_missing));
        !(has_unknown_keyword || has_duplicate || missing_positional || missing_keyword)
    }
}

fn identifier(parsed: &ParsedFile, node: Node<'_>) -> Option<String> {
    (node.kind() == "identifier").then(|| parsed.node_text(&node).nfkc().collect())
}
