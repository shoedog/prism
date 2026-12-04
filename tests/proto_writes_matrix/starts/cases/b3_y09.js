class Holder { constructor() { return Math; } }
function set(root, key, prop, value) {
  const allowed = new Set(["settings","profile"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || new Holder();
  target[prop] = value;
  return root;
}

module.exports = set;
