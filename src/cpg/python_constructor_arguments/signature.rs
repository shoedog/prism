//! Python call and signature shape shared by fixed-slot argument binding.

use crate::ast::{ParsedFile, PythonArgument};
use crate::call_graph::CallSite;
use crate::cpg::go_returns::source_call;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;
use unicode_normalization::UnicodeNormalization;

pub(in crate::cpg) struct Actuals<'tree> {
    pub(in crate::cpg) prefix: Vec<Node<'tree>>,
    positional_count: usize,
    star: bool,
    double_star: bool,
    keywords: BTreeMap<String, (usize, Node<'tree>)>,
    positional_after_keyword: bool,
}

impl<'tree> Actuals<'tree> {
    pub(in crate::cpg) fn read(parsed: &'tree ParsedFile, site: &CallSite) -> Option<Self> {
        Self::at_call(parsed, source_call(parsed, site)?)
    }

    pub(in crate::cpg) fn at_call(parsed: &'tree ParsedFile, call: Node<'tree>) -> Option<Self> {
        let args = call.child_by_field_name("arguments")?;
        if args.kind() != "argument_list" {
            return None;
        }
        let mut actuals = Self {
            prefix: Vec::new(),
            positional_count: 0,
            star: false,
            double_star: false,
            keywords: BTreeMap::new(),
            positional_after_keyword: false,
        };
        let mut cursor = args.walk();
        for (position, node) in args
            .named_children(&mut cursor)
            .filter(|node| !node.is_extra())
            .enumerate()
        {
            match parsed.python_argument_class(&node.byte_range()) {
                PythonArgument::Expression => {
                    actuals.positional_count += 1;
                    actuals.positional_after_keyword |= !actuals.keywords.is_empty();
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
                    let value = node.child_by_field_name("value")?;
                    if actuals.keywords.insert(name, (position, value)).is_some() {
                        return None;
                    }
                }
            }
        }
        Some(actuals)
    }
}

pub(in crate::cpg) struct Formal<'tree> {
    pub(in crate::cpg) name: Node<'tree>,
    keyword: String,
    required: bool,
}

pub(in crate::cpg) struct Signature<'tree> {
    pub(in crate::cpg) fixed: Vec<Formal<'tree>>,
    positional_only: usize,
    keyword_only: Vec<Formal<'tree>>,
    rest: bool,
    kw_rest: bool,
}

impl<'tree> Signature<'tree> {
    pub(in crate::cpg) fn read(parsed: &ParsedFile, function: Node<'tree>) -> Option<Self> {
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
        Some(signature)
    }

    /// An expansion may still fail at runtime. Reject syntactically certain binding
    /// errors while keeping the fixed prefix whose ordinals do not depend on it.
    pub(in crate::cpg) fn accepts(&self, actuals: &Actuals<'_>, receiver: usize) -> bool {
        let positional = receiver + actuals.positional_count;
        if receiver > self.fixed.len() {
            return false;
        }
        if positional > self.fixed.len() && !self.rest {
            return false;
        }
        let (only, either) = self.fixed.split_at(self.positional_only);
        let private = |name: &str| name.starts_with("__") && !name.ends_with("__");
        if !actuals.keywords.is_empty()
            && (actuals.keywords.keys().any(|name| private(name))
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
        let has_unknown_keyword = actuals.keywords.keys().any(|name| {
            !self.kw_rest
                && !available_keywords
                    .clone()
                    .any(|formal| formal.keyword == *name)
        });
        let has_duplicate = assigned_by_position
            .iter()
            .any(|formal| actuals.keywords.contains_key(&formal.keyword));
        let missing_positional =
            !actuals.star && only.iter().skip(positional).any(|formal| formal.required);
        let required_keyword_missing = |formal: &Formal<'_>| {
            formal.required
                && !actuals.double_star
                && !actuals.keywords.contains_key(&formal.keyword)
        };
        let missing_keyword = self.keyword_only.iter().any(required_keyword_missing)
            || (!actuals.star && remaining.iter().any(required_keyword_missing));
        !(has_unknown_keyword || has_duplicate || missing_positional || missing_keyword)
    }

    /// A fixed named formal whose entire operand is a bare identifier.
    pub(in crate::cpg) fn named_bindings<'a, 'caller>(
        &'a self,
        actuals: &'a Actuals<'caller>,
        receiver: usize,
    ) -> impl Iterator<Item = (usize, Node<'caller>, Node<'tree>)> + 'a {
        let admitted = !actuals.star
            && !actuals.double_star
            && !actuals.positional_after_keyword
            && !actuals.keywords.is_empty()
            && self.accepts(actuals, receiver);
        self.fixed
            .iter()
            .skip(
                self.positional_only
                    .max(actuals.positional_count + receiver),
            )
            .chain(&self.keyword_only)
            .filter_map(move |formal| {
                if !admitted {
                    return None;
                }
                let &(position, value) = actuals.keywords.get(&formal.keyword)?;
                (value.kind() == "identifier").then_some((position, value, formal.name))
            })
    }
}

fn identifier(parsed: &ParsedFile, node: Node<'_>) -> Option<String> {
    (node.kind() == "identifier").then(|| parsed.node_text(&node).nfkc().collect())
}
