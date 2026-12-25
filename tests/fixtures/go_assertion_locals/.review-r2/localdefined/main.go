package main
type Need interface{ N() }
type Target interface{ M() }
type E struct{}
func (E) M() {}
type HasN struct{}
func (HasN) N() {}
type Base struct{ E; HasN }
func (Base) M() {}
func local(v Need) { x := v.(Target); x.M() }
func direct(v Need) { v.(Target).M() }
func main() {
	type Local Base
	local(Local{})
	direct(Local{})
}
