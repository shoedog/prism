package main
type E struct{}
func (E) M() { println("E.M") }
type T struct{ E }
type I interface{ M() }

func local(v any) {
    x, _ := v.(I)
    {
        type I struct{}
        x.M()
    }
}
func main() { local(T{}) }
