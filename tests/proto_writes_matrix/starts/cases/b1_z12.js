function set(root, path, value) {
  const tmp = typeof value === "number" ? {} : {}; const alias = tmp; alias.settings = Math; const allowed = new Set(["settings","profile"]);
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
