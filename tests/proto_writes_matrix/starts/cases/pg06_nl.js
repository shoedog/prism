function set(root, key, prop, value) {
  const tmp = { a: {} }; const other = {}; other.b++; delete other.b; const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || tmp.a;
  target[prop] = value;
  return root;
}

module.exports = set;
