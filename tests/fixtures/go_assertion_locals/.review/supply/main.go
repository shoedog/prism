package main

type Need interface{ N() }
type Want interface{ M() string }
type E struct{}

func (E) N()        {}
func (E) M() string { return "E" }

type FieldBase struct {
	E
	N int
}
type FieldD FieldBase

func (FieldD) M() string { return "field" }

type Left struct{}

func (Left) N() {}

type Right struct{}

func (Right) N() {}

type AmbigBase struct {
	Left
	Right
}
type AmbigD AmbigBase

func (AmbigD) M() string { return "ambig" }

type Slice []int
type TaggedD Slice

func use(v Need) string { x, _ := v.(Want); return x.M() }
func main()             { println(use(E{})) }
