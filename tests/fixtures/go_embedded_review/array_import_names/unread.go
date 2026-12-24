package arraynames

import (
	// Deliberately invalid in module mode. The default import set is unproven.
	"./missing"
	"example.test/arraynames/width"
)

type UnreadDefault struct{}

func (UnreadDefault) Imported() (out [width.DotWidth]byte) { return }

type UnreadDefaultWrapper struct{ UnreadDefault }

func (UnreadDefaultWrapper) ImportedTag() {}
