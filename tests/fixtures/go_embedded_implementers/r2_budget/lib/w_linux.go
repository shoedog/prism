package lib

type Base struct{}
type W struct{ Base }

func (W) Do() {}

type I interface {
	Do()
	Name() string
}

var _ I = W{}
