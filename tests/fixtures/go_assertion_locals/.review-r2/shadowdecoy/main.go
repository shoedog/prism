package main
type E struct{}
func (E) M(){ println("E.M") }
type Outer struct{ E }
type Alias = Outer
type I interface{ M() }
func local(v any) {
    x, _ := v.(Alias)
    {
        type Alias struct{}
        x.M()
    }
}
func direct(v any) { v.(Alias).M() }
func main(){ local(Outer{}); direct(Outer{}) }
