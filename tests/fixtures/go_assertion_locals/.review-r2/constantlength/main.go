package main
type Need interface{ R([2]int) }
type Target interface{ M() }
type A struct{}
func (A) R([2]int) {}
func (A) M() {}
type B struct{}
func (B) R([1+1]int) {}
func (B) M() {}
func local(v Need) { x := v.(Target); x.M() }
func direct(v Need) { v.(Target).M() }
func main() { local(B{}); direct(B{}) }
