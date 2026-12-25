package main
type Need interface{ N() }
type Target interface{ M() }
type E int
func (E) M() { println("E.M") }
type J interface{ N() }
type JCarrier struct{ J }
type Base struct{ E; JCarrier }
type D Base
type Wrap struct{ D }
type NImpl struct{}
func (NImpl) N() {}
func local(v Need) { x, _ := v.(Target); x.M() }
func direct(v Need) { v.(Target).M() }
func main() { d:=Wrap{D{0,JCarrier{NImpl{}}}}; local(d); direct(d) }
