function set(root, key, prop, value) {
  const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || Object.getOwnPropertyDescriptor(Object.prototype, 'toString').value;
  target[prop] = value;
  return root;
}

module.exports = set;
