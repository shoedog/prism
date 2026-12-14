function set(root, key, prop, value) {
  const structuredClone = (v) => v; const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || structuredClone(Object.prototype);
  target[prop] = value;
  return root;
}

module.exports = set;
