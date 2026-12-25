package twoiface

import "example.test/f/store"

type left interface {
	GetTwo() string
	LeftTwo()
}

type right interface {
	GetTwo() string
	RightTwo()
}

type l struct{}

func (l) GetTwo() string { return "" }
func (l) LeftTwo()       {}

type r struct{}

func (r) GetTwo() string { return "" }
func (r) RightTwo()      {}

// GetTwo is ambiguous in Both: no call of it compiles.
type Both struct {
	left
	right
}

func OnLeft(x left)       { x.GetTwo() }
func OtherOfLeft(b Both)  { b.LeftTwo() }
func OtherOfRight(b Both) { b.RightTwo() }

type OwnOfBoth struct {
	left
	right
}

func (OwnOfBoth) GetTwo() string { return "" }

func OwnDecides(b OwnOfBoth) { b.GetTwo() }

type holdsRight struct{ right }

// left is nearer.
type Near struct {
	left
	holdsRight
}

func NearerInterface(n Near) { n.GetTwo() }

type holdsLeft struct{ left }

type NearStruct struct {
	r
	holdsLeft
}

func NearerStruct(n NearStruct) { n.GetTwo() }

type Foreign struct{ store.Repo }

func ForeignInterface(f *Foreign) { f.GetStore() }
