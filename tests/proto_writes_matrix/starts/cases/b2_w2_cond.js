function set(root, key, prop, value) {
  const q = key ? root : {}; q.settings = Object.prototype; const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || q;
  target[prop] = value;
  return root;
}

module.exports = set;
