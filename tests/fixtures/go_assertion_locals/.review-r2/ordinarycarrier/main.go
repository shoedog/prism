package main
type Need interface{ N() }
type Target interface{ M() }
type E struct{}
func (E) M() { panic("E.M") }
type A struct{}
func (A) M() { println("A.M") }
func (A) N() {}
type Bad struct{ E }
func (Bad) M() { println("Bad.M") }
func (Bad) N() {}
func local(v Need) { x, _ := v.(Target); x.M() }
func direct(v Need) { v.(Target).M() }
func main() { local(A{}); local(Bad{}); direct(A{}); direct(Bad{}) }
