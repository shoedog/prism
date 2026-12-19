package matrix

// T: p.f d1>u1 !
func fieldPrefixKill(p, q *T) {
	p.f = 1 // @d1
	p = q
	use(p.f) // @u1
}

// T: p.f d1>u1 + ; p.g d2>u1 -
func fieldSiblingNoKill(p *T) {
	p.f = 1 // @d1
	p.g = 2 // @d2
	use(p.f) // @u1
}

// T: p.f d1>u1 +
func fieldWholeUse(p *T, v int) {
	p.f = v // @d1
	sink(p) // @u1
}

// T: p.f d1>u1 - ; d2>u1 +
func fieldOverwrite(p *T) {
	p.f = 1 // @d1
	p.f = 2 // @d2
	use(p.f) // @u1
}

// T: p.a.f d1>u1 !
func fieldDeepPrefixKill(p, q *T) {
	p.a.f = 1 // @d1
	p.a = q
	use(p.a.f) // @u1
}

// T: p.f d1>u1 +
func fieldBranchPrefix(q *T) {
	p := mk() // @d0
	p.f = 1 // @d1
	if cond() {
		p = q
	}
	use(p.f) // @u1
}

// T: req.f d1>u1 + ; req d0>u1 +
func fieldLiteralThenPass(v int) {
	req := &T{} // @d0
	req.f = v // @d1
	sink(req) // @u1
}

// T: t.f d1>u1 +
func fieldReceiverCall(v int) {
	t := mk()
	t.f = v // @d1
	t.M() // @u1
}

// T: q.f d1>u1 +
func fieldAliasWrite(v int) {
	p := mk()
	q := p
	q.f = v // @d1
	sink(p) // @u1
}

// T: x d1>u1 - ; d1>u0 +
func ptrAliasWrite() {
	x := 1 // @d1
	p := &x // @u0
	*p = 2
	use(x) // @u1
}

// T: p.f d1>u1 -
func fieldZeroValueReset(p *T) {
	p.f = 1 // @d1
	*p = T{}
	use(p.f) // @u1
}

// T: s.f d1>u1 -
func fieldStructValueReassign() {
	var s T
	s.f = 1 // @d1
	s = T{}
	use(s.f) // @u1
}

// T: m d1>u1 +
func indexWriteWhole(k string, v int) {
	m := map[string]int{} // @d1
	m[k] = v // @d2
	use(m) // @u1
}
