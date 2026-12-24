package impl

import width "example.test/review/api"

type Base struct{}

func (Base) Sum() (out [width.Size]byte) { return }

type W struct{ Base }

func (W) Do() {}

var _ width.I = W{}

type Peer interface{ Width() [width.Size]byte }
type LabeledWrapper struct{ Peer }

func (LabeledWrapper) Label() {}

var _ width.Labeled = LabeledWrapper{}
