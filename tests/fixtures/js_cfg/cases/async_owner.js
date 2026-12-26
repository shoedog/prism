async function f(y) {
  let x = vx(1);
  if (c()) x = await vx(2);
  await 0;
  rx(3, x);
}
