package main

type Need interface{ N() }
type Want interface{ M() string }
type Marker struct{}

func (Marker) M() string { return "marker" }

type Extra struct{}

func (Extra) N() {}

func invoke(v Need) string {
	x, ok := v.(Want)
	if !ok {
		panic("assertion failed")
	}
	return x.M()
}

func rangeDirect(v Need) string {
	var items []Need = []Need{v}
	for _, item := range items {
		return item.(Want).M()
	}
	return ""
}

func main() {
	v := struct {
		Marker
		Extra
	}{}
	println(invoke(v), rangeDirect(v))
}
