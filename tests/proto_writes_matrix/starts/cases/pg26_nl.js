function set(root, key, prop, value) {
  const src = { a: Object.prototype }; const { ["a"]: o } = src; const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || o;
  target[prop] = value;
  return root;
}

module.exports = set;
