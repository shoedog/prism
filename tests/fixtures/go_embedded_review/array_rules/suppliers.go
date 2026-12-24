package arrayrules

import (
	digest "crypto/sha256"

	"example.test/arrayrules/other"
	sized "example.test/arrayrules/sizes"
)

type LocalCompound struct{}

func (LocalCompound) Compound() (out [local + 1]byte) { return } // target of UseCompound

type CompoundWrapper struct{ LocalCompound }

func (CompoundWrapper) CompoundTag() {}

var _ Compound = CompoundWrapper{}

type Qualified struct{}

func (Qualified) Imported() (out [sized.Size]byte) { return } // target of UseImported

type QualifiedWrapper struct{ Qualified }

func (QualifiedWrapper) ImportedTag() {}

var _ Imported = QualifiedWrapper{}

type Different struct{}

func (Different) Imported() (out [other.Size]byte) { return }

type DifferentWrapper struct{ Different }

func (DifferentWrapper) ImportedTag() {}

type External struct{}

func (External) PlainExternal() (out [digest.Size]byte) { return }
func (External) NamedExternal() (out [digest.Size]byte) { return } // target of UseNamedExternal

type ExternalWrapper struct{ External }

func (ExternalWrapper) PlainTag() {}
func (ExternalWrapper) NamedTag() {}

var _ PlainExternal = ExternalWrapper{} // The default import is valid Go and unresolved by Prism (#1179).
var _ NamedExternal = ExternalWrapper{}
