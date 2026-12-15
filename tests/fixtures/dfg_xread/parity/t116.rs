fn g(x: &mut i32) -> &mut i32 { x }
fn f(x: &mut i32) -> i32 {
  *g(x) = 1;
  *x
}
