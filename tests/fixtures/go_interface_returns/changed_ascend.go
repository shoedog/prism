package p

type I interface{ M() int }
type J interface {
    M() int
    N(I) int
}
type A struct{}
type B struct{}

func (A) M() int {
    src := 42
    return src
}
func (B) M() int { return 0 }

func (B) N(i I) int {
    result := i.M()
    return result
}

func outer(j J, i I) {
    result := j.N(i)
    println(result)
}
