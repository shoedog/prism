package impl

const Size = 16

type Base struct{}

func (Base) Sum() (out [Size]byte) { return }

type W struct{ Base }

func (W) Do() {}

type Peer interface{ Width() [Size]byte }
type LabeledWrapper struct{ Peer }

func (LabeledWrapper) Label() {}
