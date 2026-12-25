package main
type Need interface{ N() }
type Want interface{ M() }
type Base []int
type D Base
func (D) M() { println("D.M") }
type HasN struct{}
func (HasN) N() {}
func direct(v Need) { v.(Want).M() }
func main() {
    type Alias = D
    direct(struct{ Alias; HasN }{})
}
func local(v Need) { x := v.(Want); x.M() }
