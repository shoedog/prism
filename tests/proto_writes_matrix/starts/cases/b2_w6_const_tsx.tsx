function set(root: any, key: string, prop: string, value: any) {
  const allowed = new Set(["settings","profile","display"]);
  if (!allowed.has(key)) return root;
  const target = root[key] || SHARED;
  target[prop] = value;
  return root;
}
declare const SHARED: any;

module.exports = set;
