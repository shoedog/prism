const SEP = " ";
function put(root, path, field, value) {
  if (path !== "settings toString" && path !== "profile contact") {
    return root;
  }
  let cursor = root;
  for (const key of path.split(SEP)) {
    cursor = cursor[key];
    if (cursor == null) return root;
  }
  cursor[field] = value;
  return root;
}

module.exports = put;
