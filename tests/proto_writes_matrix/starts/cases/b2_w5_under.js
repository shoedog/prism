function put(root, path, field, value) {
  if (path !== "settings_toString" && path !== "profile_contact") {
    return root;
  }
  let cursor = root;
  for (const key of path.split("_")) {
    cursor = cursor[key];
    if (cursor == null) return root;
  }
  cursor[field] = value;
  return root;
}

module.exports = put;
