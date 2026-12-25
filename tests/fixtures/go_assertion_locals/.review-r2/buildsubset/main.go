package main
type Need interface{ N() }
type Target interface{ M() }
type Base []int
type D Base
type A struct{}
func (A) M() { println("A.M") }
func (A) N() {}
func local(v Need) { x, _ := v.(Target); x.M() }
func direct(v Need) { v.(Target).M() }
func main() { local(A{}); direct(A{}); extra() }
