package p
type I interface{ M() int }
type A struct{}
type B struct{}
func use(int) {}
func (A) M() int {
    src := 42
    use(src)
    return src
}
func (B) M() int { return 0 }
func Run(i I) {
    a := i.M()
    println(a)
}
