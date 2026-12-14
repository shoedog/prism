function set(root, path, value) {
  const allowed = new Set(["getInt8"]);
  const keys = path.split(".");
  let cursor = new DataView(new ArrayBuffer(1));
  for (const key of keys.slice(0, -1)) {
    if (!allowed.has(key)) return root;
    cursor = cursor[key];
    if (cursor == null) return root;
  }
  cursor[keys[keys.length - 1]] = value;
  return root;
}

module.exports = set;
