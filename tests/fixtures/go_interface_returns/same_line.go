package p
type I interface{ M(int) int }
type A struct{}
type B struct{}
func (A) M(x int) int {
    return x
}
func (B) M(x int) int {
    return 0
}
func use(int) {}
func Run(i I) {
    src := 42
    a, b := i.M(src), i.M(0)
    use(a)
    use(b)
}
