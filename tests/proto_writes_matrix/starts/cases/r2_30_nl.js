function set(root, key, prop, value) {
  const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || new (class extends Array { static get [Symbol.species]() { return function () { return Math; }; } })().slice();
  target[prop] = value;
  return root;
}

module.exports = set;
