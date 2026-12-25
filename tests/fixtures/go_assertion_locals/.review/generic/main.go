package main

type Need interface{ N() }
type Want interface{ M() string }
type I interface{ N() }
type NoNeed interface{}
type E struct{}

func (E) M() string { return "E" }

type G struct{}

func (G) M() string { return "G" }
func (G) N()        {}

type Box[I any] struct {
	Items []I
	V     I
}

func direct(b Box[NoNeed]) string {
	for _, v := range b.Items {
		return v.(Want).M()
	}
	return ""
}
func local(b Box[NoNeed]) string {
	for _, v := range b.Items {
		x, _ := v.(Want)
		return x.M()
	}
	return ""
}
func control(b []Need) string {
	for _, v := range b {
		x, _ := v.(Want)
		return x.M()
	}
	return ""
}
func main() {
	println(direct(Box[NoNeed]{Items: []NoNeed{E{}}}), local(Box[NoNeed]{Items: []NoNeed{E{}}}), control([]Need{G{}}))
}
