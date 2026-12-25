package main

type Need interface{ N() }
type Want interface{ M() string }
type Base []int
type D Base

func (D) M() string { return "D" }

type HasN struct{}

func (HasN) N()            {}
func direct(v Need) string { return v.(Want).M() }
func main() {
	println(direct(struct {
		D
		HasN
	}{}))
}
