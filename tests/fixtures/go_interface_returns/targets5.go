package p
type I interface{ M() int }
type A struct{}
func (A) M() int {
    src := 42
    return src
}
type B1 struct{}
func (B1) M() int { return 0 }
type B2 struct{}
func (B2) M() int { return 0 }
type B3 struct{}
func (B3) M() int { return 0 }
type B4 struct{}
func (B4) M() int { return 0 }
func Run(i I) {
    a := i.M()
    println(a)
}
