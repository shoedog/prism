package main

type Need interface{ N() }
type Target interface{ M() }
type A struct{  }
func (A) M() { println("A.M") }
func (A) N() {}
type Readable interface{ X() }; type E struct{ Readable }
func (E) M() { panic("E.M") }
func local(v Need) { x, _ := v.(Target); x.M() }
func direct(v Need) { v.(Target).M() }
func main() { local(A{}); direct(A{}) }
