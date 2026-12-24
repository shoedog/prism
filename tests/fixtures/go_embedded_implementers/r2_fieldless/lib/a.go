package lib

type Base struct{}

func (Base) Name() string { return "" }

type Scalar string
type Tag Scalar
type W struct {
	Base
	Tag
}

func (W) Do() {}

type I interface {
	Do()
	Name() string
}

var _ I = W{}
