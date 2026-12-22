const viaArrow = (existing: any, end: any) => {
  let text = "";
  if (existing) {
    text = existing.text;
  } else {
    text = end.text;
  }
  return text;
};
function viaDecl(existing: any, end: any) {
  let text = "";
  if (existing) {
    text = existing.text;
  } else {
    text = end.text;
  }
  return text;
}
export const viaExport = (existing: any, end: any) => {
  let text = "";
  if (existing) {
    text = existing.text;
  }
  return text;
};
class K {
  m(existing: any) {
    let text = "";
    if (existing) {
      text = existing.text;
    }
    return text;
  }
  f = (existing: any) => {
    let text = "";
    if (existing) {
      text = existing.text;
    }
    return text;
  };
}
function outer(existing: any) {
  let text = "";
  function inner() {
    text = existing.text;
  }
  inner();
  return text;
}
