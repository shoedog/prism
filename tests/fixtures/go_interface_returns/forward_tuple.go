package p
type I interface{ M() (int,int) }
type A struct{}
type B struct{}
func constant(_ int) int { return 0 }
func (A) M() (int,int) {
    src := 42
    return constant(src), 7
}
func (B) M() (int,int) { return 0, 7 }
func use(int) {}
func Run(i I) {
    a, _ := i.M()
    use(a)
}
