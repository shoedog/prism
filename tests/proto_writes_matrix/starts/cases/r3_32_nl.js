function set(root, key, prop, value) {
  const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || new Proxy(function () {}, { apply: () => Math })();
  target[prop] = value;
  return root;
}

module.exports = set;
