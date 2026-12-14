function set(root, path, value, other, first) {
  const f = (key) => { root.settings = cursor[key]; }; const allowed = new Set(["settings","profile","display"]);
  const keys = path.split(".");
  let cursor = root;
  f(first);
  for (const key of keys.slice(0, -1)) {
    if (!allowed.has(key)) return root;
    cursor = cursor[key];
    if (cursor == null) return root;
  }
  cursor[keys[keys.length - 1]] = value;
  return root;
}

module.exports = set;
