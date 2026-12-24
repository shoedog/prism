package p

type Top interface {
	EmptyA
	EmptyB
}
type Base struct{}

func (Base) Name() {}

type W struct {
	Top
	Base
}

func (W) Do() {}

type I interface {
	Do()
	Name()
}

var _ I = W{}

func Use(i I) { i.Do(); i.Name() }
