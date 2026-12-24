package qualified

import "example.test/e/dep"

type I interface {
	Do()
	Name() string
}

func Use(i I) {
	i.Do()
	i.Name()
}

type W struct{ dep.Base }

func (W) Do() {} // target

type V struct{ dep.Namer }

func (*V) Do() {} // target
