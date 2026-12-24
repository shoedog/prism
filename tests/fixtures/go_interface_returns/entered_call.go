package p

type Big interface { M(int) int }
type Small interface { M(int) int; SmallOnly() }

type A struct{}
type B struct{}
type C struct{}
type D struct{}

func (A) SmallOnly() {}
func (B) SmallOnly() {}

func (A) M(x int) int {
    return x
}
func (B) M(x int) int {
    return 0
}
func (C) M(x int) int {
    return 0
}
func (D) M(x int) int {
    return 0
}

func entry(b Big) {
    src := 42
    b.M(src)
}
func other(s Small) {
    result := s.M(0)
    println(result)
}
