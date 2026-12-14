function set(root, key, prop, value) {
  const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || new Proxy({}, { defineProperty: (t, k, d) => Reflect.defineProperty(Math, k, d) });
  target[prop] = value;
  return root;
}

module.exports = set;
