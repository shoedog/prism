function put(root, path, field, value) {
  if (path !== "settings.XtoString" && path !== "profile.Xcontact") {
    return root;
  }
  let cursor = root;
  for (const key of path.split(".X")) {
    cursor = cursor[key];
    if (cursor == null) return root;
  }
  cursor[field] = value;
  return root;
}

module.exports = put;
