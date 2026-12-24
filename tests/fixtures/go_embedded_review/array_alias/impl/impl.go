package impl

import "example.test/review/sizes"

const Size = 32

type Local = [Size]byte

type Base struct{}

func (Base) Sum() (out sizes.Vector)      { return }
func (Base) Local() (out Local)           { return }
func (Base) Chain() (out sizes.Chain)     { return }
func (Base) Slice([]sizes.Vector)         {}
func (Base) Map(map[string]sizes.Vector)  {}
func (Base) Literal() (out sizes.Literal) { return }

type W struct{ Base }

func (W) Do() {}

type Declared struct{}

func (Declared) Same() (out sizes.Vector) { return }

type Peer interface{ PeerSum() sizes.Vector }
type PeerWrapper struct{ Peer }

func (PeerWrapper) PeerTag() {}
