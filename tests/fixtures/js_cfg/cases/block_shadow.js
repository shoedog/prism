function f(y) {
  let x = vx(1);
  {
    let x = c();
    x = foo();
    c(x);
  }
  rx(2, x);
}
