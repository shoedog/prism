function set(root, key, prop, value) {
  const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || Object.defineProperty(Math, "mark", { value: 1, configurable: true });
  target[prop] = value;
  return root;
}

module.exports = set;
