package p
type I interface{ M() int }
type A struct{}
func (A) M() int {
    src := 42
    return src
}
type B1 struct{}
func (B1) M() int { return 0 }
func Run(i I) {
    a := i.M()
    println(a)
}
