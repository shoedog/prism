package p
func id(v int) int {
    return v
}
func inner(q int) { println(q) }
func chain(p int) { inner(p) }
type I interface{ M(int) int }
type A struct{}
type B struct{}
func (A) M(y int) int {
    return y+1
}
func (B) M(y int) int { return 0 }
func Run(i I, c bool) {
    src := 42
    var u int
    if c {
        u = id(src)
    } else {
        a := src
        b := a
        d := b
        u = d
    }
    chain(u)
    first := i.M(
        src,
    )
    second := i.M(
        src,
    )
    println(first)
    println(second)
}
