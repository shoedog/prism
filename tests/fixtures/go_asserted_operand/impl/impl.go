package impl

import (
	"os"

	"example.test/asserted/api"
)

type both struct{}

func (both) Close() error { return nil }
func (both) Name() string { return "" } // target

// Its Close comes from a type of the module.
type base struct{}

func (*base) Close() error { return nil }

type embeds struct{ *base }

func (embeds) Name() string { return "" } // target

// Its Close comes from a type outside the module.
type file struct{ *os.File }

func (file) Name() string { return "" } // target

// Its Close comes from an interface.
type wraps struct{ api.Peer }

func (wraps) Name() string { return "" } // target

// inner has no Close, but outer embeds it and has one: the call reaches inner.Name.
type inner struct{}

func (inner) Name() string { return "" } // target

type outer struct{ inner }

func (outer) Close() error { return nil }

// A defined type has the fields of its struct, so the promoted methods too.
type defined embeds

func (defined) Name() string { return "" } // target

// None of these can be in an api.Peer.
type bare struct{}

func (bare) Name() string { return "" } // no Close

type num int

func (num) Name() string { return "" } // no Close

type other struct{ num }

func (other) Name() string { return "" } // no Close
