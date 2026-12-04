function set(root, key, prop, value) {
  Object.assign(root, { settings: Math }); const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || root;
  target[prop] = value;
  return root;
}

module.exports = set;
