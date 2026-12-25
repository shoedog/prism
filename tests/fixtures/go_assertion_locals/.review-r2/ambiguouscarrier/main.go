package main

type Need interface{ N() }
type Target interface{ M() }
type A struct{  }
func (A) M() { println("A.M") }
func (A) N() {}
type E struct{}
type Other struct{}; func (Other) M(){ panic("Other.M") }; type Bad struct{ E; Other }; func (Bad) N(){}
func (E) M() { panic("E.M") }
func local(v Need) { x, _ := v.(Target); x.M() }
func direct(v Need) { v.(Target).M() }
func main() { local(A{}); direct(A{}) }
