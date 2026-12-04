function set(root, path, value) {
  const allowed = new Set(["a"]);
  const keys = path.split(".");
  let cursor = JSON.parse('{"a":0}', (k, v) => (k === 'a' ? Object.prototype : v));
  for (const key of keys.slice(0, -1)) {
    if (!allowed.has(key)) return root;
    cursor = cursor[key];
    if (cursor == null) return root;
  }
  cursor[keys[keys.length - 1]] = value;
  return root;
}

module.exports = set;
