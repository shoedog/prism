package main

type E struct{}

func (E) M() string { return "E" }

type Outer struct{ E }
type Collision = Outer

func local(v any) string  { x, _ := v.(Collision); return x.M() }
func direct(v any) string { return v.(Collision).M() }
func main()               { println(local(Outer{}), direct(Outer{})) }
