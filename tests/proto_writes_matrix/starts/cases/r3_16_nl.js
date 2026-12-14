function set(root, key, prop, value) {
  const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || (() => { const b = new ArrayBuffer(4); b.constructor = { [Symbol.species]: function () { return Buffer.from("x").buffer; } }; return b.slice(0, 4); })();
  target[prop] = value;
  return root;
}

module.exports = set;
