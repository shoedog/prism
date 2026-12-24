package arrayrules

import (
	"crypto/sha256"
	explicit "crypto/sha256"

	"example.test/arrayrules/sizes"
)

const local = 4

type Compound interface {
	Compound() [local + 1]byte
	CompoundTag()
}

func UseCompound(i Compound) { i.Compound() }

type Imported interface {
	Imported() [width.Size]byte
	ImportedTag()
}

func UseImported(i Imported) { i.Imported() }

type PlainExternal interface {
	PlainExternal() [sha256.Size]byte
	PlainTag()
}

func UsePlainExternal(i PlainExternal) { i.PlainExternal() }

type NamedExternal interface {
	NamedExternal() [explicit.Size]byte
	NamedTag()
}

func UseNamedExternal(i NamedExternal) { i.NamedExternal() }

const offset = 1

type Offset interface {
	Offset() [width.Size + offset]byte
	OffsetTag()
}

func UseOffset(i Offset) { i.Offset() }
