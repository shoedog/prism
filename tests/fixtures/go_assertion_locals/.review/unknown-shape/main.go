package main

type int struct{ Value string }
type Underlying = int
type Record Underlying
type Leaf struct{}

func (Leaf) Deep() string { return "leaf" }

type Carrier struct {
	Record
	Leaf
}

func invoke(v any) string {
	x, _ := v.(Carrier)
	return x.Deep()
}

func main() { println(invoke(Carrier{})) }
