function set(root, path, value) {
  const tmp = { settings: {} }; const present = typeof tmp === 'object' && tmp.settings != null; if (!present) return root; const allowed = new Set(["settings","profile"]);
  const keys = path.split(".");
  let cursor = tmp;
  for (const key of keys.slice(0, -1)) {
    if (!allowed.has(key)) return root;
    cursor = cursor[key];
    if (cursor == null) return root;
  }
  cursor[keys[keys.length - 1]] = value;
  return root;
}

module.exports = set;
