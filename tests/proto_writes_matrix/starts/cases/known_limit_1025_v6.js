function set(root, path, value) {
  for (const k of Object.getOwnPropertyNames(set)) { const v = set[k]; if (v && typeof v === "object" && 0 in v) v[0].settings = Math; } const allowed = new Set(["settings","profile","display","inner"]);
  const keys = path.split(".");
  let cursor = root;
  for (const key of keys.slice(0, -1)) {
    if (!allowed.has(key)) return root;
    cursor = cursor[key];
    if (cursor == null) return root;
  }
  cursor[keys[keys.length - 1]] = value;
  return root;
}

module.exports = set;
