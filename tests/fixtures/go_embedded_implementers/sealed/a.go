package sealed

import "example.test/e/dep"

// W and V are dep.Sealed: they have dep's `seal`.
type W struct{ dep.Open }

func (W) Do() {} // target of dep

type V struct{ dep.Sealed }

func (V) Do() {} // target of dep

func Run() { dep.Use(W{}); dep.Use(V{}) }
