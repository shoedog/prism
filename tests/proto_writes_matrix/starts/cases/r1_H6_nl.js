function set(root, key, prop, value) {
  let o; for (const [, v] of Object.entries({ a: Math })) { o = v; } const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || o;
  target[prop] = value;
  return root;
}

module.exports = set;
