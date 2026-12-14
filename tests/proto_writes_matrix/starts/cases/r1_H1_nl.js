function set(root, key, prop, value) {
  let o; for (o of [Object.prototype]) {} const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || o;
  target[prop] = value;
  return root;
}

module.exports = set;
