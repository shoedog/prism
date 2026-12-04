function set(root, key, prop, value) {
  const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || require("diagnostics_channel").channel("pp");
  target[prop] = value;
  return root;
}

module.exports = set;
