package app

import (
	"example.com/m1d/bet"
	"example.com/m1d/lib"
	"example.com/m1d/pin"
)

// WS rows: one name declared in sibling blocks from different calls (census class W5).

// WS01: two sibling `if` blocks, each `client := pkg.NewClient()`.
func WS01(a, b bool) string {
	r := ""
	if a {
		client := pin.NewClient()
		r += client.Send()
	}
	if b {
		client := bet.NewClient()
		r += "|" + client.Send()
	}
	return r
}

func mkLT() *lib.T { return &lib.T{} }
func mkLU() *lib.U { return &lib.U{} }

// WS02: the same with functions of the caller's own package, in switch clauses.
func WS02(k int) string {
	switch k {
	case 1:
		x := mkLT()
		return x.M("a")
	case 2:
		x := mkLU()
		return x.M("a")
	}
	return ""
}

// WS03: an inner block redeclares the name from another call; the outer use follows it.
func WS03() string {
	x := mkLT()
	{
		x := mkLU()
		_ = x.M("a")
	}
	return x.M("a")
}
