function set(root, key, prop, value) {
  const held = {}; Object.assign(held, root); const allowed = new Set(["settings","profile"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || held;
  target[prop] = value;
  return root;
}

module.exports = set;
