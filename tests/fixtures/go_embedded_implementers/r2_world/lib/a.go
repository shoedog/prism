package lib

type Top interface{ Mid }
type Base struct{}

func (Base) Name() string { return "" }

type W struct {
	Top
	Base
}

func (W) Do() {}

type I interface {
	Do()
	Name() string
}

var _ I = W{}
