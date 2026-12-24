package p

type I interface{ M() int }
type J interface {
    M() int
    N(int)
}
type A struct{}
type B struct{}

func (A) M() int {
    src := 42
    return src
}
func (B) M() int { return 0 }

func (B) N(n int) {
    println(n)
}

func run(i I, j J) {
    result := i.M()
    j.N(result)
}
