package main

import "example.org/parity/foreign"

type Need interface{ foreign.Remote }
type LocalNeed interface{ N() }
type Want interface{ M() string }
type Good struct{}

func (Good) N()        {}
func (Good) M() string { return "good" }

type Bad struct{}

func (Bad) M() string                    { return "bad" }
func direct(v Need) string               { return v.(Want).M() }
func local(v Need) string                { x, _ := v.(Want); return x.M() }
func directParen(v LocalNeed) string     { return (v.(Want)).M() }
func localParen(v LocalNeed) string      { x, _ := v.(Want); return (x).M() }
func normal(v LocalNeed) string          { x, _ := v.(Want); return x.M() }
func localParensInit(v LocalNeed) string { x, _ := (v.(Want)); return x.M() }
func fieldAny() string                   { h := Host{Bad{}, nil}; x, _ := h.V.(Want); return x.M() }

type Host struct {
	V      any
	Values []any
}

func (h Host) ownAny() string { x, _ := h.V.(Want); return x.M() }
func (h Host) rangeAny() string {
	for _, v := range h.Values {
		x, _ := v.(Want)
		return x.M()
	}
	return ""
}
func main() {
	println(direct(Good{}), local(Good{}), directParen(Good{}), localParen(Good{}), normal(Good{}), localParensInit(Good{}))
	h := Host{Bad{}, []any{Bad{}}}
	println(h.ownAny(), h.rangeAny(), fieldAny())
}
