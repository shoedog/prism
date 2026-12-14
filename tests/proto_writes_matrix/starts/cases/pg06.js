function set(root, path, value) {
  const tmp = { a: {} }; const other = {}; other.b++; delete other.b; const allowed = new Set(["settings","profile","display"]);
  const keys = path.split(".");
  let cursor = tmp.a;
  for (const key of keys.slice(0, -1)) {
    if (!allowed.has(key)) return root;
    cursor = cursor[key];
    if (cursor == null) return root;
  }
  cursor[keys[keys.length - 1]] = value;
  return root;
}

module.exports = set;
