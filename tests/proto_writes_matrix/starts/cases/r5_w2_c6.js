function set(root, path, value, other, first) {
  const allowed = new Set(["settings","profile","display"]);
  const keys = path.split(".");
  let cursor = root;
  { const key = first; root.settings = cursor[key]; }
  for (const key of keys.slice(0, -1)) {
    if (!allowed.has(key)) return root;
    cursor = cursor[key];
    if (cursor == null) return root;
  }
  cursor[keys[keys.length - 1]] = value;
  return root;
}

module.exports = set;
