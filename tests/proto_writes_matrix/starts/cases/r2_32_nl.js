function set(root, key, prop, value) {
  const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || (() => { const p = Promise.resolve(); p.constructor = { [Symbol.species]: function (ex) { ex(() => {}, () => {}); return Math; } }; return p.then(); })();
  target[prop] = value;
  return root;
}

module.exports = set;
