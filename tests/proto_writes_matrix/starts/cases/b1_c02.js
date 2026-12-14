function set(root, path, value) {
  if (!Object.hasOwn(root, "settings") || "profile" in root || root.settings === undefined) return root; const allowed = new Set(["settings","a"]);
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
