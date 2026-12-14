function set(root: any, key: string, prop: string, value: any) {
  const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || NS.SHARED;
  target[prop] = value;
  return root;
}
declare namespace NS { const SHARED: any; }

module.exports = set;
