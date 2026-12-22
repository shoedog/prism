package app

import "example.com/m1d/lib"

// PB rows: the same shadowing forms with a PARAMETER base. No same-file decoy on purpose: these rows
// show what today's binding count answers for a typed base, which is the lane the receiver base joins.

// PB01: `:=` in a nested block shadows the parameter.
func PB01(p *Svc, o *Other) string {
	{
		p := o
		return p.t.M("a")
	}
}

// PB02: select receive.
func PB02(p *Svc, ch <-chan *Other) string {
	select {
	case p := <-ch:
		return p.t.M("a")
	}
}

// PB03: type-switch variable.
func PB03(p *Svc, v any) string {
	switch p := v.(type) {
	case *Other:
		return p.t.M("a")
	}
	return p.t.M("a")
}

// PB04: range variable.
func PB04(p *Svc, os []*Other) string {
	for _, p := range os {
		return p.t.M("a")
	}
	return ""
}

// PB05: if-init name.
func PB05(p *Svc, o *Other) string {
	if p := o; p != nil {
		return p.t.M("a")
	}
	return ""
}

// PB06: a function literal's parameter.
func PB06(p *Svc) string {
	f := func(p *Other) string { return p.t.M("a") }
	return f(&Other{t: &lib.U{}})
}

// PB07 to PB09: direct method calls on a shadowed parameter.
func PB07(p *Svc, o *Other) string {
	{
		p := o
		return p.Do("a")
	}
}

func PB08(p *Svc, ch <-chan *Other) string {
	select {
	case p := <-ch:
		return p.Do("a")
	}
}

func PB09(p *Svc, o *Other) string {
	if p := o; p != nil {
		return p.Do("a")
	}
	return ""
}

// PB10: control, no shadow.
func PB10(p *Svc) string { return p.t.M("a") + "|" + p.Do("a") }

// PB11: a function-local type hides the package type `node` (which has add); the local type gets add from dcCL.
func PB11() string {
	type node struct{ dcCL }
	x := node{}
	return x.add("a")
}

// PB12: the same with the pointer-literal form of slice 3.
func PB12() string {
	type node struct{ dcCL }
	x := &node{}
	return x.add("a")
}

// PB13: a function-local alias of an imported type.
func PB13() string {
	type lt = lib.T
	x := &lt{}
	return x.M("a")
}
