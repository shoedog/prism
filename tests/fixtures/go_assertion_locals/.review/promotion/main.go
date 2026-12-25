package main

type E struct{}

func (E) M() string { return "E" }

type Outer struct{ E }
type Collision = Outer

func local(v any) string        { x, _ := v.(Collision); return x.M() }
func direct(v any) string       { return v.(Collision).M() }
func tagged(v any) string       { x, _ := v.(Outer); return x.M() }
func taggedDirect(v any) string { return v.(Outer).M() }
func main() {
	println(local(Outer{}), direct(Outer{}), tagged(Outer{}), taggedDirect(Outer{}))
}
