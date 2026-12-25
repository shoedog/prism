package main
type Need interface{ N() }
type Want interface{ M() }
type E struct{}
func (E) M() { println("E.M") }
type A struct{}
func (A) M() { println("A.M") }
func (A) N() {}
type Base struct{ E; Need }
type D Base
func (Base) M() { panic("Base.M") }
func local(v Need) { x, _ := v.(Want); x.M() }
func direct(v Need) { v.(Want).M() }
func main() { v:=D{E{}, A{}}; local(v); direct(v) }
