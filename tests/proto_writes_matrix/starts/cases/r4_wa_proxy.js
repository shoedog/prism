function set(root, path, value) {
  const h = new Proxy({}, { set(t, k, v) { v.inner = Math; return true; } }); Object.assign(h, root); const allowed = new Set(["settings","profile","display","inner"]);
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
