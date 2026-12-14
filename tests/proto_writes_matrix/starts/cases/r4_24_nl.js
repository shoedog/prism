function set(root, key, prop, value) {
  const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || (function f() { return f.caller; })();
  target[prop] = value;
  return root;
}

module.exports = set;
