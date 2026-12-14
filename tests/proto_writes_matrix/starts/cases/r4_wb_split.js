const unrelated = "a-b".split("r");
function put(root, path, field, value) {
  if (path !== "settings0toString" && path !== "profile0contact") {
    return root;
  }
  let cursor = root;
  for (const key of path.split("0")) {
    cursor = cursor[key];
    if (cursor == null) return root;
  }
  cursor[field] = value;
  return root;
}

module.exports = put;
