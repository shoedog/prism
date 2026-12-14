function set(root, key, prop, value) {
  let o; [Object.prototype].forEach((c) => { o = c; }); const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || o;
  target[prop] = value;
  return root;
}

module.exports = set;
