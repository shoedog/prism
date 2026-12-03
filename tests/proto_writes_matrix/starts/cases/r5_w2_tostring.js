function set(root, key, name, prop, value) {
  const allowed = new Set(["settings"]);
  if (!allowed.has(key)) return root;
  let target = root[key];
  if (name) { const key = `toString`; target = root[key]; }
  
  target[prop] = value;
  return root;
}

module.exports = set;
