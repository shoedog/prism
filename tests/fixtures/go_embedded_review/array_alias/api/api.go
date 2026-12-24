package api

import (
	"example.test/review/impl"
	"example.test/review/sizes"
)

const Size = 32

type Foreign interface {
	Do()
	Sum() [impl.Size]byte
}

type Local interface {
	Do()
	Local() [impl.Size]byte
}

type Chain interface {
	Do()
	Chain() [impl.Size]byte
}

type Slice interface {
	Do()
	Slice([][impl.Size]byte)
}

type Map interface {
	Do()
	Map(map[string][impl.Size]byte)
}

type Literal interface {
	Do()
	Literal() [16]byte
}

type Same interface {
	Do()
	Sum() sizes.Vector
}

type RequiredAlias interface {
	Do()
	Written() sizes.Vector
}

type Written interface {
	Do()
	Written() [Size]byte
}

type WrittenBase struct{}

func (WrittenBase) Written() (out [Size]byte) { return }

type WrittenWrapper struct{ WrittenBase }

func (WrittenWrapper) Do() {}

type Declared interface{ Same() sizes.Vector }

type Peer interface {
	PeerTag()
	PeerSum() [impl.Size]byte
}

var (
	_ Local    = impl.W{}
	_ Literal  = impl.W{}
	_ Same     = impl.W{}
	_ Written  = WrittenWrapper{}
	_ Declared = impl.Declared{}
)

func UseForeign(i Foreign)             { i.Do(); i.Sum() }
func UseLocal(i Local)                 { i.Do(); i.Local() }
func UseChain(i Chain)                 { i.Do(); i.Chain() }
func UseSlice(i Slice)                 { i.Do(); i.Slice(nil) }
func UseMap(i Map)                     { i.Do(); i.Map(nil) }
func UseLiteral(i Literal)             { i.Do(); i.Literal() }
func UseSame(i Same)                   { i.Do(); i.Sum() }
func UseRequiredAlias(i RequiredAlias) { i.Do(); i.Written() }
func UseWritten(i Written)             { i.Do(); i.Written() }
func UseDeclared(i Declared)           { i.Same() }
func UsePeer(i Peer)                   { i.PeerTag() }
