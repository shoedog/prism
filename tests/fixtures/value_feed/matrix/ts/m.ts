function r_t01(p0: string) {
  let src = source();
  const t = wrap(
    src,
  ) as string;
  sink(t);
}

function r_t02(p0: string) {
  let src = source();
  const t: string =
    wrap(src);
  sink(t);
}

function r_t03(p0: string) {
  let src = source();
  const a = wrap(src); const t = clean();
  sink(t);
}

