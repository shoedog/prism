package main
type Need interface{ Close() error }
type Target interface{ M() }
type A struct{}
func (A) Close() error { return nil }
func (A) M() { println("A.M") }
type B struct{}
func (B) Close() {}
func (B) M() { panic("B.M") }
func local(v Need) { x, _ := v.(Target); x.M() }
func direct(v Need) { v.(Target).M() }
func main() { local(A{}); direct(A{}) }
