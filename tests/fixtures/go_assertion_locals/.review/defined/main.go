package main

type Need interface{ N() }
type Want interface{ M() string }
type E struct{}

func (E) M() string { return "E" }

type Base struct{ E }
type D Base

func (D) N()               {}
func (D) M() string        { return "D" }
func direct(v Need) string { return v.(Want).M() }
func local(v Need) string  { x, _ := v.(Want); return x.M() }
func main()                { println(direct(Wrapped{}), local(Wrapped{})) }

type Wrapped struct{ D }
