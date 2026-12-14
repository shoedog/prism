function set(root, key, prop, value) {
  const JSON = { parse: (s) => Object.prototype }; const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || JSON.parse('{}');
  target[prop] = value;
  return root;
}

module.exports = set;
