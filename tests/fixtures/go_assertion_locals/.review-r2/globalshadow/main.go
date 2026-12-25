package main
type E struct{}
func (E) M() { println("E.M") }
type T struct{ E }
type I interface{ M() }
var x, _ = any(T{}).(T)
func local(v any) {

    {
        type T struct{}
        x.M()
    }
}
func main() { local(T{}) }
