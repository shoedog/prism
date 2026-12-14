function set(root, path, value) {
  const allowed = new Set(["__proto__"]);
  const keys = path.split(".");
  let cursor = JSON.parse('{"__proto__":{}}');
  for (const key of keys.slice(0, -1)) {
    if (!allowed.has(key)) return root;
    cursor = cursor[key];
    if (cursor == null) return root;
  }
  cursor[keys[keys.length - 1]] = value;
  return root;
}

module.exports = set;
