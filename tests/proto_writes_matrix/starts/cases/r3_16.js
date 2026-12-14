function set(root, path, value) {
  const allowed = new Set(["settings","profile","display"]);
  const keys = path.split(".");
  let cursor = (() => { const b = new ArrayBuffer(4); b.constructor = { [Symbol.species]: function () { return Buffer.from("x").buffer; } }; return b.slice(0, 4); })();
  for (const key of keys.slice(0, -1)) {
    if (!allowed.has(key)) return root;
    cursor = cursor[key];
    if (cursor == null) return root;
  }
  cursor[keys[keys.length - 1]] = value;
  return root;
}

module.exports = set;
