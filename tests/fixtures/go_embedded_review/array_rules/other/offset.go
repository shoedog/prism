package other

import "example.test/arrayrules/sizes"

const offset = 2

type ForeignOffset struct{}

func (ForeignOffset) Offset() (out [width.Size + offset]byte) { return }

type ForeignOffsetWrapper struct{ ForeignOffset }

func (ForeignOffsetWrapper) OffsetTag() {}
