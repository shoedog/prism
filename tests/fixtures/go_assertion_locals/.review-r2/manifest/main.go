package main
type E struct{}
func (E) M(){ println("E.M") }
type I interface{ M() }
type Base struct{ E }
type D Base
func local(v any) { x, _ := v.(D); x.M() }
func direct(v any) { v.(D).M() }
func main(){ local(D{}); direct(D{}) }
