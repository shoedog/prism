function clean(x) {
  return "k";
}

function r_j01(p0: any) {
  const src = source();
  const t = wrap(src, 1);
  sink(t);
}

function r_j02(p0: any) {
  const src = source();
  const t = wrap(
    src,
    1,
  );
  sink(t);
}

async function r_j03(p0: any) {
  const src = source();
  const t = await wrap(
    src
  );
  sink(t);
}

function r_j04(p0: any) {
  const src = source();
  let t;
  t = wrap(
    src
  );
  sink(t);
}

function r_j05(p0: any) {
  const src = source();
  const t = (wrap(
    (src)
  ));
  sink(t);
}

function r_j06(p0: any) {
  const src = source();
  const t = wrap(other(
    src
  ));
  sink(t);
}

function r_j07(p0: any) {
  const src = source();
  const t = p0.wrap(
    src
  );
  sink(t);
}

function r_j08(p0: any) {
  const src = source();
  const t = wrap(
    1,
    src
  );
  sink(t);
}

function r_j09(p0: any) {
  const src = source();
  const t =
    src;
  sink(t);
}

function r_j10(p0: any) {
  const src = source();
  var t = wrap(
    src
  );
  sink(t);
}

function r_j11(p0: any) {
  const src = source();
  const t = wrap(1,
    src); // note
  sink(t);
}

function r_j12(p0: any) {
  const src = source();
  const t = wrap(
    src, src
  );
  sink(t);
}

function r_j13(p0: any) {
  const src = source();
  let t;
  t =
    src;
  sink(t);
}

function r_j20(p0: any) {
  const src = source();
  const t = wrap(
    ...src
  );
  sink(t);
}

function r_j21(p0: any) {
  const src = source();
  const t = new Box(
    src
  );
  sink(t);
}

function r_j22(p0: any) {
  const src = source();
  const t =
    `ls ${src}`;
  sink(t);
}

function r_j23(p0: any) {
  const src = source();
  const t = p0
    ? src
    : 1;
  sink(t);
}

function r_j24(p0: any) {
  const src = source();
  const t = "ls " +
    src;
  sink(t);
}

function r_j25(p0: any) {
  const src = source();
  const t = wrap({
    k: src,
  });
  sink(t);
}

function r_j26(p0: any) {
  const src = source();
  const t = wrap([
    src,
  ]);
  sink(t);
}

function r_j27(p0: any) {
  const src = source();
  const t = wrap(
    src.name
  );
  sink(t);
}

function r_j28(p0: any) {
  const src = source();
  const { t } = wrap(
    src
  );
  sink(t);
}

function r_j29(p0: any) {
  const src = source();
  p0.t = wrap(
    src
  );
  sink(p0.t);
}

function r_j30(p0: any) {
  const src = source();
  const t = wrap?.(
    src
  );
  sink(t);
}

function r_j31(p0: any) {
  const src = source();
  const t = p0?.wrap(
    src
  );
  sink(t);
}

function r_j32(p0: any) {
  const src = source();
  let t = "";
  t += wrap(
    src
  );
  sink(t);
}

function r_j33(p0: any) {
  const src = source();
  const t = wrap(
    src
  ), u = 1;
  sink(t);
}

function r_j34(p0: any) {
  const src = source();
  const t = make()(
    src
  );
  sink(t);
}

function r_j35(p0: any) {
  const src = source();
  const t = wrap(
    src
  ).trim();
  sink(t);
}

function r_j40(p0: any) {
  const src = source();
  const t = clean(src);
  sink(t);
}

function r_j41(p0: any) {
  const src = source();
  const t = clean(
    src
  );
  sink(t);
}

function r_j42(p0: any) {
  const src = source();
  const t = wrap(1,
    2); other(src);
  sink(t);
}

function r_j43(p0: any) {
  const src = source();
  const t = wrap(
    () => src
  );
  sink(t);
}

function r_j44(p0: any) {
  const src = source();
  const t = wrap(
    src ? 1 : 2
  );
  sink(t);
}

function r_j45(p0: any) {
  const src = source();
  const t = wrap(
    typeof src
  );
  sink(t);
}

function r_j46(p0: any) {
  const src = source();
  const t = wrap(
    src === 1
  );
  sink(t);
}

function r_j47(p0: any) {
  const src = source();
  let u;
  const t = wrap(
    src, (u = 1)
  );
  sink(t);
}

function r_j48(p0: any) {
  const src = source();
  const t = wrap(
    src, () => src
  );
  sink(t);
}
