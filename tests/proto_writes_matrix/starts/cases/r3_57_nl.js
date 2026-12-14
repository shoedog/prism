function set(root, key, prop, value) {
  const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || Object.values(globalThis)[0];
  target[prop] = value;
  return root;
}

module.exports = set;
