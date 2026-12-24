use super::stdlib;
use std::collections::BTreeSet;

#[derive(PartialEq, Eq)]
pub(super) enum Route {
    File(String),
    Outside,
    Unproved,
}

pub(super) fn route(module: &str, paths: &BTreeSet<String>) -> Route {
    if !module.split('.').all(|part| {
        !part.is_empty()
            && part
                .bytes()
                .enumerate()
                .all(|(i, b)| b == b'_' || b.is_ascii_alphabetic() || (i > 0 && b.is_ascii_digit()))
    }) {
        return Route::Unproved;
    }
    let mut prefix = String::new();
    let mut parts = module.split('.').peekable();
    let top = parts.peek().copied().unwrap_or_default();
    let stem = module.replace('.', "/");
    if stdlib::module(top) {
        return if has_root(top, paths) {
            Route::Unproved
        } else {
            Route::Outside
        };
    }
    while let Some(part) = parts.next() {
        if !prefix.is_empty() {
            prefix.push('/');
        }
        prefix.push_str(part);
        if paths.contains(&format!("{prefix}/"))
            || extension_at(&prefix, paths)
            || parts.peek().is_some() && paths.contains(&format!("{prefix}.py"))
        {
            return Route::Unproved;
        }
    }
    let flat = format!("{stem}.py");
    let package = format!("{stem}/__init__.py");
    match (paths.contains(&flat), paths.contains(&package)) {
        (true, true) => Route::Unproved,
        (true, false) => Route::File(flat),
        (false, true) => Route::File(package),
        (false, false) if has_root(top, paths) => Route::Unproved,
        (false, false) => Route::Outside,
    }
}

fn extension_at(stem: &str, paths: &BTreeSet<String>) -> bool {
    let prefix = format!("{stem}.");
    paths
        .range(prefix.clone()..)
        .take_while(|p| p.starts_with(&prefix))
        .any(|p| p.ends_with(".pyd") || p.ends_with(".so"))
}

pub(super) fn has_root(name: &str, paths: &BTreeSet<String>) -> bool {
    let dir = format!("{name}/");
    extension_at(name, paths)
        || paths.contains(&format!("{name}.py"))
        || paths
            .range(dir.clone()..)
            .next()
            .is_some_and(|p| p.starts_with(&dir))
}

pub(super) fn import_path(file: &str, module: &str) -> Option<String> {
    if !module.starts_with('.') {
        return Some(module.to_owned());
    }
    let level = module.bytes().take_while(|&b| b == b'.').count();
    let (dir, _) = file.rsplit_once('/')?;
    let mut parts: Vec<_> = dir.split('/').collect();
    parts.truncate(parts.len().checked_sub(level - 1)?);
    if parts.is_empty() {
        return None;
    }
    let relative = &module[level..];
    if !relative.is_empty() {
        parts.push(relative);
    }
    Some(parts.join("."))
}

pub(super) fn test_file(file: &str) -> bool {
    file.ends_with("/conftest.py")
        || file == "conftest.py"
        || crate::navigation::code_context::classify_file(file).is_test
}
