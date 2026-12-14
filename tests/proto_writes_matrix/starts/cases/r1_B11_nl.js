function set(root, key, prop, value) {
  const allowed = new Set(["env"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || process;
  target[prop] = value;
  return root;
}

module.exports = set;
