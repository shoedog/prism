package app

import (
	"bytes"
	"strings"

	"example.com/m1d/lib"
	rn "example.com/m1d/misnamed"
	"example.com/m1d/ver/v2"
)

// dcCL: same-file decoys for the own-file preference.
type dcCL struct{}

func (dcCL) M(s string) string   { return "app.dcCL.M" }
func (dcCL) String() string      { return "app.dcCL.String" }
func (dcCL) add(s string) string { return "app.dcCL.add" }
func (dcCL) Log() string         { return "app.dcCL.Log" }

func CL01() string { x := &lib.T{}; return x.M("a") }
func CL02() string { x := &node{}; return x.add("a") }
func CL03() string { x := new(lib.T); return x.M("a") }
func CL04() string { x := new(node); return x.add("a") }
func CL05() string { var x = &lib.T{}; return x.M("a") }
func CL06() string { var x = new(lib.T); return x.M("a") }
func CL07() string { x := lib.T{}; return x.String() }

// CL08: a later assignment cannot change the static type of x.
func CL08() string {
	x := &lib.T{Name: "n"}
	x = &lib.T{}
	return x.M("a")
}

// CL09, CL10: aligned multi-name declarations.
func CL09() string { a, b := &lib.T{}, &lib.U{}; return a.M("a") + "|" + b.M("a") }
func CL10() string { var a, b = &lib.T{}, &lib.U{}; return a.M("a") + "|" + b.M("a") }

// CL11 to CL13: literal and allocation receivers without a local.
func CL11() string { return (&lib.T{}).M("a") }
func CL12() string { return new(lib.T).M("a") }
func CL13() string { return lib.T{}.String() }

// CL17 to CL19: the same receivers with a type of the caller's own package.
func CL17() string { return (&node{}).add("a") }
func CL18() string { return new(node).add("a") }
func CL19() string { var x = &node{}; return x.add("a") }

// CL14: multi-line literal.
func CL14() string {
	x := &lib.T{
		Name: "n",
	}
	return x.M("a")
}

// CL15: the local is used inside a function literal.
func CL15() string {
	x := &lib.T{}
	f := func() string { return x.M("a") }
	return f()
}

// CL16: declared in an outer block, used in a nested block, with a sibling block that declares another x.
func CL16(c bool) string {
	x := &lib.T{}
	if c {
		x := &lib.U{}
		return x.M("a")
	}
	return x.M("a")
}

// CL20 to CL24: the initializer reads an OUTER variable of the same name (package variable px, or a parameter).
var px *lib.U = &lib.U{}

type wrapT struct{ n string }

func (w *wrapT) M(s string) string { return "app.wrapT.M" }

func CL20() string {
	px := &wrapT{n: px.M("a")}
	return px.n + "|" + px.M("a")
}

func CL21() string {
	px := wrapT{n: px.M("a")}
	return px.n + "|" + px.M("a")
}

func CL22() string {
	var px = &wrapT{n: px.M("a")}
	return px.n + "|" + px.M("a")
}

func CL23() string {
	px, n := &wrapT{}, px.M("a")
	return n + "|" + px.M("a")
}

func CL24(px *lib.U) string {
	{
		px := &wrapT{n: px.M("a")}
		return px.n + "|" + px.M("a")
	}
}

// CL30, CL31: `new` is a local function value or a parameter, not the builtin.
func CL30() string {
	new := func(v *lib.T) *lib.U { return &lib.U{} }
	tv := &lib.T{}
	x := new(tv)
	return x.M("a")
}

func CL31(new func(*lib.T) *lib.U) string {
	tv := &lib.T{}
	x := new(tv)
	return x.M("a")
}

// CL40 to CL43: Go 1.26 new(expr): the operand is a VALUE.
func CL40() string { v := lib.T{}; x := new(v); return x.M("a") }

func CL41() string {
	wrapT := lib.U{}
	x := new(wrapT)
	return x.M("a")
}

func mkT() lib.T { return lib.T{} }

func CL42() string { x := new(mkT()); return x.M("a") }

type hold struct{ T lib.U }

func CL43() string {
	lib := hold{}
	x := new(lib.T)
	return x.M("a")
}

// CL50, CL51: the qualifier is a default name that differs from the path tail, and an explicit alias.
func CL50() string { x := &ver.Ctx{}; return x.Log() }
func CL51() string { x := new(rn.R); return x.M("a") }

// CL60 to CL62, CL64: standard-library receivers.
func CL60() string { b := new(bytes.Buffer); return b.String() }
func CL61() string { sb := &strings.Builder{}; return sb.String() }
func CL62() string { var b bytes.Buffer; return b.String() }

type bholder struct{ Buffer lib.U }

func CL64() string {
	bytes := bholder{}
	b := new(bytes.Buffer)
	return b.String()
}
