package main

type Need interface{ N() }
type Want interface{ M() string }
type E struct{}

func (E) M() string { return "E" }

type HasN struct{}

func (HasN) N() {}

type Host struct{ V Need }

func (h Host) direct() string { return h.V.(Want).M() }
func (h Host) rangeDirect(vs []Need) string {
	for _, v := range vs {
		return v.(Want).M()
	}
	return ""
}
func main() {
	v := struct {
		E
		HasN
	}{}
	println(Host{v}.direct(), Host{}.rangeDirect([]Need{v}))
}
