package main
import "example.org/privateoperand/foreign"
type Need interface{ N() }
type Target interface{ M() }
type A struct{ foreign.Token }
func (A) M() { println("A.M") }
func (A) N() {}
type E struct{}
func (E) eval() {}
func (E) M() { panic("E.M") }
func local(v foreign.Need) { x, _ := v.(Target); x.M() }
func direct(v foreign.Need) { v.(Target).M() }
func main() { local(A{}); direct(A{}) }
