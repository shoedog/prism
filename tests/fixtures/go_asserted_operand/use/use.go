package use

import (
	"io"

	"example.test/asserted/api"
)

type holder struct {
	peer  api.Peer
	peers []api.Peer
	byID  map[int]api.Peer
}

var shared api.Peer

func KnownParam(p api.Peer) { p.(api.Named).Name() }

func KnownVar() {
	var p api.Peer = api.New()
	p.(api.Named).Name()
}

func KnownPackageVar() { shared.(api.Named).Name() }

func KnownResult() {
	p := api.New()
	p.(api.Named).Name()
}

func KnownField(h holder) { h.peer.(api.Named).Name() }

func KnownAssertion(v any) {
	p := v.(api.Peer)
	p.(api.Named).Name()
}

func KnownAssertionOk(v any) {
	if p, ok := v.(api.Peer); ok {
		p.(api.Named).Name()
	}
}

func KnownParens(p api.Peer) { (p).(api.Named).Name() }

// The interface of the operand has its Close from another one.
func KnownWide(p api.Wide) { p.(api.Named).Name() }

func KnownRange(h holder) {
	for _, p := range h.peers {
		p.(api.Named).Name()
	}
}

func OpenIndex(h holder) {
	p, ok := h.byID[1]
	if ok {
		p.(api.Named).Name()
	}
}

func OpenAny(v any) { v.(api.Named).Name() }

// The range value has the map element type, even when it shadows a parameter.
func KnownShadowedRange(p api.Named, h holder) {
	for _, p := range h.byID {
		p.(api.Named).Name()
	}
}

// ok is no Peer.
func OpenSecond(v any) {
	_, p := v.(api.Peer)
	any(p).(api.Named).Name()
}

// Prism reads no type of a call here.
func OpenCall() { api.New().(api.Named).Name() }

type foreign interface{ io.Closer }

// The methods of an interface of another module or the standard library are not known.
func OpenForeign(p foreign) { p.(api.Named).Name() }
