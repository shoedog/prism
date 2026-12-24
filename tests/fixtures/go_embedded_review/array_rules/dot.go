package arrayrules

import . "example.test/arrayrules/other"

type Dot struct{}

func (Dot) Imported() (out [Size]byte) { return }

type DotWrapper struct{ Dot }

func (DotWrapper) ImportedTag() {}
