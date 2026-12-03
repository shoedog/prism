function set(root, path, value) {
  ((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((root)))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))))); const allowed = new Set(["settings","profile","display"]);
  const keys = path.split(".");
  let cursor = root;
  for (const key of keys.slice(0, -1)) {
    if (!allowed.has(key)) return root;
    cursor = cursor[key];
    if (cursor == null) return root;
  }
  cursor[keys[keys.length - 1]] = value;
  return root;
}

module.exports = set;
