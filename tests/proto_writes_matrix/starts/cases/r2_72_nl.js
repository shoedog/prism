function set(root, key, prop, value) {
  const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || typeof root === "object" ? root : Object.prototype;
  target[prop] = value;
  return root;
}

module.exports = set;
