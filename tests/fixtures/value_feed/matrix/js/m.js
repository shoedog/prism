function r_j01(p0) {
  let src = source();
  const t = wrap(src, 1);
  sink(t);
}

function r_j02(p0) {
  let src = source();
  const t = wrap(
    src,
    1,
  );
  sink(t);
}

function r_j03(p0) {
  let src = source();
  const t = wrap(src,
    1);
  sink(t);
}

function r_j04(p0) {
  let src = source();
  const t =
    src + 1;
  sink(t);
}

function r_j05(p0, base) {
  let src = source();
  const t = base
    .concat(src)
    .trim();
  sink(t);
}

function r_j05x(p0, base) {
  let src = source();
  const t = base.concat(src).trim();
  sink(t);
}

function r_j05y(p0) {
  let src = source();
  const t = src.trim().toLowerCase();
  sink(t);
}

function r_j06a(p0) {
  let src = source();
  const t = `a
${src}`;
  sink(t);
}

function r_j06b(p0) {
  let src = source();
  const t = "a" +
    src;
  sink(t);
}

function r_j07(p0, flag) {
  let src = source();
  const t = flag
    ? src
    : "x";
  sink(t);
}

function r_j08(p0) {
  let src = source();
  let a, t;
  a = t = wrap(
    src
  );
  sink(t);
}

function r_j09(p0) {
  let src = source();
  let t = "";
  t += wrap(
    src
  );
  sink(t);
}

function r_j10a(p0) {
  let src = source();
  const { a: t, b: u } = pick(
    src,
  );
  sink(u);
}

function r_j10b(p0) {
  let src = source();
  const {
    a: t,
  } = pick(src);
  sink(t);
}

function r_j11(p0) {
  let src = source();
  const [t, u] = [src, 1];
  sink(u);
}

function r_j12a(p0) {
  let src = source();
  const a = wrap(src), t = clean();
  sink(t);
}

function r_j12b(p0) {
  let src = source();
  const a = wrap(src),
    t = clean();
  sink(t);
}

function r_j13(p0) {
  let src = source();
  for (const t of items(
    src
  )) {
    sink(t);
  }
}

function r_j13x(p0) {
  let src = source();
  for (const t of items(src)) {
    sink(t);
  }
}

function hJ14(a) {
  return wrap(
    a,
  );
}

function r_j14(p0) {
  let src = source();
  const t = hJ14(src);
  sink(t);
}

function hJ14x(a) {
  return wrap(a);
}

function r_j14x(p0) {
  let src = source();
  const t = hJ14x(src);
  sink(t);
}

function hJ15(a, b) {
  sink(a);
}

function r_j15(p0) {
  let src = source();
  hJ15(
    src,
    1,
  );
}

function hJ15b(a, b) {
  return a;
}

function r_j15b(p0) {
  let src = source();
  const t = hJ15b(
    src,
    1,
  );
  sink(t);
}

function r_j16a(p0) {
  let src = source();
  const t = () => src;
  sink(t);
}

function r_j16b(p0) {
  let src = source();
  const t = run(() => {
    use(src);
  });
  sink(t);
}

function r_j16c(p0) {
  let src = source();
  const t = wrap(
    src,
    (v) => v.x,
  );
  sink(t);
}

function r_j17(p0) {
  let src = source();
  const a = wrap(src); const t = clean();
  sink(t);
}

function r_j18(p0) {
  let src = source();
  let t = 0;
  if (src) t = clean();
  sink(t);
}

function r_j19(p0) {
  let src = source();
  const t = {
    k: src,
  };
  sink(t);
}

async function r_j20(p0) {
  let src = source();
  const t = await wrap(
    src,
  );
  sink(t);
}

function r_j23(p0) {
  let src = source();
  const t = src
    ?? "x";
  sink(t);
}

function r_j24(p0, o) {
  let src = source();
  o.field =
    src;
  sink(o.field);
}

function hJ40(a) {
  return clean();
}

function r_j40(p0) {
  let src = source();
  const t = hJ40(src);
  sink(t);
}

function hJ41(a) {
  return clean();
}

function r_j41(p0) {
  let src = source();
  const t = hJ41(
    src,
  );
  sink(t);
}

