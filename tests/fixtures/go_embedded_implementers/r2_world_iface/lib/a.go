package lib

type Top interface {
	Mid
	Name()
}
type W struct{ Top }

func (W) Do() {}
