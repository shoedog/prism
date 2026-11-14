package p
func g(x *int) *int { return x }
func f(x *int) int {
  *g(x) = 1
  return *x
}
