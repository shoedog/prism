function set(root, path, value) {
  const allowed = new Set(["settings","profile","display"]);
  const keys = path.split(".");
  let cursor = { ...new Proxy({}, { ownKeys: () => ["settings"], getOwnPropertyDescriptor: () => ({ value: 0, enumerable: true, configurable: true }), get: () => Math }) };
  for (const key of keys.slice(0, -1)) {
    if (!allowed.has(key)) return root;
    cursor = cursor[key];
    if (cursor == null) return root;
  }
  cursor[keys[keys.length - 1]] = value;
  return root;
}

module.exports = set;
