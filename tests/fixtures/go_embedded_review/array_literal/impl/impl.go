package impl

import "example.test/review/api"

type Base struct{}

func (Base) Sum() (out [32]byte) { return }

type W struct{ Base }

func (W) Do() {}

var _ api.I = W{}

func (Base) Transform(map[[32.0]byte][2][]byte) {}
func (W) Tag()                                  {}

var _ api.Nested = W{}
