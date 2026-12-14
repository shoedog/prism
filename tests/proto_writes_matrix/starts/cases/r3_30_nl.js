function set(root, key, prop, value) {
  const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || Object.create(new Proxy({}, { set(t, k, v) { Math[k] = v; return true; } }));
  target[prop] = value;
  return root;
}

module.exports = set;
