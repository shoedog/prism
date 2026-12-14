function set(root, key, prop, value) {
  const allowed = new Set(["settings","profile"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || new Object();
  target[prop] = value;
  return root;
}

module.exports = set;
