package main
import "io"
type Need interface{ N() }
type Target interface{ M() }
type A struct{}
func (A) M() {}
func (A) N() {}
type E struct{}
func (E) M() {}
type HasN struct{}
func (HasN) N() {}
type Other struct{}
func (Other) M() {}
type Witness struct { field struct{ E; io.Closer } }
func local(v Need) { x := v.(Target); x.M() }
func direct(v Need) { v.(Target).M() }
func main() { local(A{}); direct(A{}) }
