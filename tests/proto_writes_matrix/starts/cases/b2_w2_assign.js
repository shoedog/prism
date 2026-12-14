function set(root, key, prop, value) {
  const copy = {}; Object.assign(copy, root); copy.settings.inner = Math; const allowed = new Set(["settings","profile","display","inner"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || root.settings[key] || copy;
  target[prop] = value;
  return root;
}

module.exports = set;
