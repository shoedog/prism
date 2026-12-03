function set(root, key, prop, value) {
  const holder = root; holder.settings = Math; const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || holder;
  target[prop] = value;
  return root;
}

module.exports = set;
