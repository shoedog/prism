package assertions

import "example.org/assertions/foreign"

type S struct{}

func (S) Mark()     {}
func (S) Nested()   {}
func (*S) Pointer() {}

type I interface{ Invoke() }
type Impl struct{}

func (Impl) Invoke() {}
func (Impl) Cross()  {}

type A = S
type Outer struct{ Embed }
type Embed struct{}

func (Embed) Promoted() {}

type Collision = Outer
type TaggedOuter struct{ Embed }
type Box[T any] struct{}

func (Box[T]) Generic() {}

type Writer struct{}

func (Writer) Flush()    {}
func (S) Writer() Writer { return Writer{} }

type LocalEmbed struct{}

func (LocalEmbed) Mark() {}

var global, globalOK = any(S{}).(S)
var writtenGlobal S

func forms(v any, ch chan S, m map[string]S) {
	s, ok := v.(S)
	s.Mark() // case: short
	_ = ok
	b, _ := v.(S)
	b.Mark() // case: blank
	if x, ok := v.(S); ok {
		x.Mark() // case: if
	} else {
		x.Mark() // case: else
	}
	if x, ok := v.(S); !ok {
		return
	} else {
		x.Mark() // case: negated_else
	}
	switch x, ok := v.(S); ok {
	case true:
		x.Mark() // case: switch
	}
	guard, ok := v.(S)
	if !ok {
		return
	}
	guard.Mark() // case: guard
	once := v.(S)
	once.Mark() // case: single
	var spec, specOK = v.(S)
	spec.Mark() // case: local_var
	_ = specOK
	global.Mark()        // case: package_var
	writtenGlobal.Mark() // case: package_written
	var iface I
	iface, ok = v.(Impl)
	iface.Invoke() // case: assignment
	iface, fresh := v.(Impl)
	iface.Invoke() // case: redeclaration
	_, _ = ok, fresh
	rcv, _ := <-ch
	rcv.Mark() // case: receive
	idx, _ := m[""]
	idx.Mark() // case: map
	var w S
	w.Mark() // case: written
}

func typesAndChain(v any) {
	p, _ := v.(*S)
	p.Pointer() // case: pointer
	var pw *S
	pw.Pointer() // case: pointer_written
	i, _ := v.(I)
	i.Invoke() // case: interface
	var iw I
	iw.Invoke() // case: interface_written
	r, _ := v.(foreign.Remote)
	r.Cross() // case: imported_interface
	var rw foreign.Remote
	rw.Cross() // case: imported_interface_written
	a, _ := v.(A)
	a.Mark() // case: alias
	var aw A
	aw.Mark() // case: alias_written
	e, _ := v.(Outer)
	e.Promoted() // case: promoted
	var ew Outer
	ew.Promoted() // case: promoted_written
	g, _ := v.(Box[int])
	g.Generic() // case: generic
	var gw Box[int]
	gw.Generic() // case: generic_written
	u, _ := v.(interface{ Invoke() })
	u.Invoke() // case: unnamed_iface
	var uw interface{ Invoke() }
	uw.Invoke() // case: unnamed_iface_written
	f, _ := v.(func())
	f() // case: unnamed_func
	var fw func()
	fw() // case: unnamed_func_written
	partial, _ := v.(foreign.Partial)
	partial.Incomplete() // case: partial
	var partialW foreign.Partial
	partialW.Incomplete() // case: partial_written
	c, _ := source().(S)
	c.Mark() // case: operand_call
	n, _ := v.(interface{ Nested() }).(S)
	n.Mark()           // case: operand_assertion
	c.Writer().Flush() // case: chain
	var cw S
	cw.Writer().Flush() // case: chain_written
}

func source() any { return S{} }

func scopes(v any) {
	x, _ := v.(S)
	x.Mark() // case: before_shadow
	{
		var x LocalEmbed
		x.Mark() // case: inner_x
	}
	x = S{}
	x.Mark() // case: reassignment
	_ = &x
	x.Mark() // case: address_taken
	_ = func() {
		x.Mark() // case: closure
	}
	type S struct{ LocalEmbed }
	local, _ := v.(S)
	local.Mark() // case: local_type
	var localW S
	localW.Mark() // case: local_type_written
	x.Mark()      // case: type_shadow_at_use
}

func qualify(v any) {
	x, _ := v.(foreign.Partial)
	var w foreign.Partial
	foreign := 0
	_ = foreign
	x.Incomplete() // case: package_shadow_at_use
	w.Incomplete() // case: package_shadow_written
}

func knownLimits(v any) {
	x, _ := v.(Collision)
	x.Promoted() // case: alias_collision
	var w Collision
	w.Promoted() // case: alias_collision_written
	y, _ := v.(TaggedOuter)
	y.Promoted() // case: optional_override
	var wy TaggedOuter
	wy.Promoted() // case: optional_override_written
}
