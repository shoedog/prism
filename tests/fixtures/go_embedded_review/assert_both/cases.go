package sample

import "io"

type I interface {
	Do()
	Name() string
}
type J interface{ Extra() }

type Base struct{}

func (Base) Name() string { return "" }

type W struct{ Base }

func (W) Do() {}

type Direct struct{}

func (Direct) Do()          {}
func (Direct) Name() string { return "" }
func (Direct) Extra()       {}

func Assert(j J)               { j.(I).Name() }
func AssertUnread(r io.Reader) { r.(I).Name() }

func (W) Extra() {}

var _ interface {
	I
	J
} = W{}
