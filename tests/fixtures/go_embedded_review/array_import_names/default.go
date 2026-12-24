package arraynames

import "example.test/arraynames/width"

type DefaultRequirement interface {
	Imported() [width.DotWidth]byte
	ImportedTag()
}

func UseDefaultSet(i DefaultRequirement) { i.Imported() }

type KnownDefault struct{}

func (KnownDefault) Imported() (out [width.DotWidth]byte) { return } // target of UseDefaultSet

type KnownDefaultWrapper struct{ KnownDefault }

func (KnownDefaultWrapper) ImportedTag() {}

var _ DefaultRequirement = KnownDefaultWrapper{}
