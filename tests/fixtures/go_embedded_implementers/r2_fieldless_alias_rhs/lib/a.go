package lib

type Base struct{}

func (Base) Name() {}

type W struct {
	Base
	Tag
}

func (W) Do() {}

type I interface {
	Do()
	Name()
}

var _ I = W{}
