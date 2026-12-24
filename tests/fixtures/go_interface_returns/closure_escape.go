package p
type I interface{ M() int }
type A struct{}
type B struct{}
func (A) M() int {
    src := 42
    return src
}
func (B) M() int { return 0 }
func use(int) {}
func Run(i I) {
    result := 0
    _ = func() {
        result = i.M()
    }
    use(result)
}
