package p
type I interface{ M() int }
type A struct{}
type B struct{}
func constant(_ int) int { return 0 }
func (A) M() int {
    src := 42
    return constant(src)+1
}
func (B) M() int { return 0 }
func use(int) {}
func Run(i I) {
    a := i.M()
    use(a)
}
