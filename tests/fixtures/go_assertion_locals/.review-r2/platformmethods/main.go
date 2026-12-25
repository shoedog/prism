package main
type Need interface { M(); Name() }
type Target interface { M() }
type A struct{}
func (A) M() {}
func (A) Name() {}
type D int
func (D) Name() {}
func local(v Need) { x := v.(Target); x.M() }
func direct(v Need) { v.(Target).M() }
func main() { local(D(1)); direct(D(1)) }
