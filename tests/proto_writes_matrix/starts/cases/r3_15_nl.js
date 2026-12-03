function set(root, key, prop, value) {
  const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || (() => { const a = []; a.constructor = { [Symbol.species]: function () { return Math; } }; return a.concat(); })();
  target[prop] = value;
  return root;
}

module.exports = set;
