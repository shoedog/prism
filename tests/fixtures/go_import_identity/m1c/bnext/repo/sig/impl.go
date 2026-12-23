package sig

import (
	a1 "example.org/ext/pkg/v2"
	a2 "example.org/ext/zzz"
)

type C1 struct{}

func (C1) M(a1.T) {}

type C2 struct{}

func (C2) M(a2.T) {}

var _ I = C2{}

func SG8(i I, t a2.T) { i.M(t) }
