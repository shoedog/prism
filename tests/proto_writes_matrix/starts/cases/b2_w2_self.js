function set(root, key, prop, value) {
  const defaults = root; defaults[key] = defaults[key] || Math; const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || defaults;
  target[prop] = value;
  return root;
}

module.exports = set;
