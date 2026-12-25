package app

import "example.com/m1d/lib"

// dcRB: same-file decoys for the own-file preference.
type dcRB struct{}

func (dcRB) M(s string) string   { return "app.dcRB.M" }
func (dcRB) String() string      { return "app.dcRB.String" }
func (dcRB) add(s string) string { return "app.dcRB.add" }
func (dcRB) Name() string        { return "app.dcRB.Name" }
func (dcRB) Ping() string        { return "app.dcRB.Ping" }

func (s *Svc) RB01() string { return s.t.M("a") }
func (s *Svc) RB02() string { return s.tv.String() }
func (s *Svc) RB03() string { return s.n.add("a") }
func (s *Svc) RB04() string { return s.in.t.M("a") }
func (s *Svc) RB05() string { return s.d.Do("a") }
func (s *Svc) RB06() string { return s.hook("a") }
func (s Svc) RB07() string  { return s.t.M("a") }

// RB10: a select receive declares `s` for its clause.
func (s *Svc) RB10(ch <-chan *Other) string {
	r := s.t.M("a")
	select {
	case s := <-ch:
		r += "|" + s.t.M("a")
	}
	return r + "|" + s.t.M("a")
}

// RB11: `:=` in a nested block.
func (s *Svc) RB11(o *Other) string {
	r := s.t.M("a")
	{
		s := o
		r += "|" + s.t.M("a")
	}
	return r + "|" + s.t.M("a")
}

// RB12: range variable.
func (s *Svc) RB12(os []*Other) string {
	r := ""
	for _, s := range os {
		r += s.t.M("a")
	}
	return r + "|" + s.t.M("a")
}

// RB13: type-switch variable (per clause), then the receiver after the switch.
func (s *Svc) RB13(v any) string {
	r := ""
	switch s := v.(type) {
	case *Other:
		r = s.t.M("a")
	case *Svc:
		r = s.t.M("a")
	}
	return r + "|" + s.t.M("a")
}

// RB14: captured receiver in a function literal; a literal's own parameter named like the receiver.
func (s *Svc) RB14() string {
	f := func() string { return s.t.M("a") }
	g := func(s *Other) string { return s.t.M("a") }
	return f() + "|" + g(&Other{t: &lib.U{}})
}

// RB15: `var` in a nested block.
func (s *Svc) RB15(o *Other) string {
	if o != nil {
		var s = o
		return s.t.M("a")
	}
	return s.t.M("a")
}

// RB16: an if-init name is visible in the else branch.
func (s *Svc) RB16(o *Other) string {
	if s := o; s == nil {
		return "nil"
	} else {
		return s.t.M("a")
	}
}

// RB17: for-init and switch-init names.
func (s *Svc) RB17(o *Other) string {
	r := ""
	for s := o; r == ""; {
		r = s.t.M("a")
	}
	switch s := o; {
	default:
		r += "|" + s.t.M("a")
	}
	return r + "|" + s.t.M("a")
}

// RB18: named result of a function literal.
func (s *Svc) RB18() string {
	h := func() (s *Other, r string) {
		s = &Other{t: &lib.U{}}
		r = s.t.M("a")
		return
	}
	_, r := h()
	return r + "|" + s.t.M("a")
}

// RB19: the receiver is spelled like the import `lib` of this file.
func (lib *Svc) RB19() string { return lib.t.M("a") }

// RB20: the receiver is rebound by a plain assignment (same variable, same static type).
func (s *Svc) RB20(o *Svc) string {
	s = o
	return s.t.M("a")
}

// RB21, RB22: alias and defined-type receivers.
func (s *SvcAlias) RB21() string { return s.t.M("a") }
func (s *Sub) RB22() string      { return s.t.M("a") }

// RB23, RB24: generic receiver; a concrete field and a field of the type parameter.
func (b *Box[E]) RB23() string { return b.t.M("a") }
func (b *Box[E]) RB24() string { return b.v.M("a") }

// RB25 to RB30: chain shapes outside the 1-2 field hops.
func (d *Deep) RB25() string { return d.l1.l2.t3.M("a") }
func (d *Deep) RB26() string { return d.items[0].M("a") }
func (d *Deep) RB27() string { return d.get().M("a") } // go/types selects (*lib.T).M from the result of d.get().
func (s *Svc) RB28() string  { return (s.t).M("a") }
func (s *Svc) RB29() string  { return (*s).t.M("a") }
func (d *Deep) RB30() string { return d.byKey["k"].M("a") }

// RB32, RB33: `t` promoted through an embedded struct; the explicit embedded hop.
func (s *Svc4) RB32() string { return s.t.M("a") }
func (s *Svc4) RB33() string { return s.base.t.M("a") }

// RB34: a package-level variable as the base inside a method (not the receiver).
var pv *Other = &Other{t: &lib.U{}}

func (s *Svc) RB34() string { return pv.t.M("a") }

// RB35: unnamed and blank receivers; `s` is then the package variable below.
var s *Other = &Other{t: &lib.U{}}

func (*Sub) RB35() string    { return s.t.M("a") }
func (_ *Svc4) RB36() string { return s.t.M("a") }

// BV01: the field's type is declared once per platform.
func (s *netSvc) BV01() string { return s.c.Ping() }
func BV02(s *netSvc) string    { return s.c.Ping() }
