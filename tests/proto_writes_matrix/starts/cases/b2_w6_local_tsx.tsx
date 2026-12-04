function set(root: any, key: string, prop: string, value: any) {
  let local: any; const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || local;
  target[prop] = value;
  return root;
}

module.exports = set;
