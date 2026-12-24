package arraynames

import (
	"context"
	digest "crypto/sha256"
)

type I interface {
	Size() [digest.Size]byte
	Tag()
}

func UseImportNames(i I) { i.Size() }

type Good struct{}

func (Good) Size() (out [digest.Size]byte) { return } // target of UseImportNames

type GoodWrapper struct{ Good }

func (GoodWrapper) Tag() {}

var _ I = GoodWrapper{}

const DotWidth = 4

type DotRequirement interface {
	Width() [DotWidth]context.Context
	WidthTag()
}

func UseDotConflict(i DotRequirement) { i.Width() }

type NoDot struct{}

func (NoDot) Width() (out [DotWidth]context.Context) { return } // target of UseDotConflict

type NoDotWrapper struct{ NoDot }

func (NoDotWrapper) WidthTag() {}

var _ DotRequirement = NoDotWrapper{}
