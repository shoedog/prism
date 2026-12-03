function set(root, path, value) {
  const allowed = new Set(["resize"]);
  const keys = path.split(".");
  let cursor = new ArrayBuffer(8, { maxByteLength: 16 });
  for (const key of keys.slice(0, -1)) {
    if (!allowed.has(key)) return root;
    cursor = cursor[key];
    if (cursor == null) return root;
  }
  cursor[keys[keys.length - 1]] = value;
  return root;
}

module.exports = set;
