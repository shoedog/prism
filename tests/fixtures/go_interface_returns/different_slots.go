package p
type I interface{ M() (int,int) }
type A struct{}
type B struct{}
func (A) M() (int,int) {
    src := 42
    return src, 0
}
func (B) M() (int,int) { return 0, 0 }
func use(int) {}
func Run(i I) {
    var a int
    var b int
    a, a = i.M()
    b = a
    use(b)
}
