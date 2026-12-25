package main
type Need interface{ N() }
type Target interface{ M() }
type E struct{}
func (E) M() { panic("E.M") }
type A struct{}
func (A) M() { println("A.M") }
func (A) N() {}
var keep = struct{ *E }{}
func direct(v Need) { v.(Target).M() }
func local(v Need) { x, _ := v.(Target); x.M() }
func main() { direct(A{}); local(A{}) }
