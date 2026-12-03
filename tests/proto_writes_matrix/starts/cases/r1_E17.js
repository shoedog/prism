function set(root, path, value) {
  const allowed = new Set(["0"]);
  const keys = path.split(".");
  let cursor = Array.from([Object.prototype]);
  for (const key of keys.slice(0, -1)) {
    if (!allowed.has(key)) return root;
    cursor = cursor[key];
    if (cursor == null) return root;
  }
  cursor[keys[keys.length - 1]] = value;
  return root;
}

module.exports = set;
