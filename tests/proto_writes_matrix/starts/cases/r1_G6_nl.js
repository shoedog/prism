function set(root, key, prop, value) {
  arguments[0] = Object.prototype; const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || root;
  target[prop] = value;
  return root;
}

module.exports = set;
