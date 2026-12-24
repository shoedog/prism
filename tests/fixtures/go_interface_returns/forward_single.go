package p
type I interface{ M(int) int }
type A struct{}
type B struct{}
func (A) M(x int) int {
    return id(x)
}
func (B) M(x int) int {
    return 0
}
func use(int) {}
func id(x int) int { return x }
func Run(i I) {
    a := i.M(0)
    use(a)
    b := A{}.M(0)
    use(b)
}
