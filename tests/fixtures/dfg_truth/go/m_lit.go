package matrix

// T: x d1>u1 + ; d2>u1 -
func litDeferredWriteThenUse() {
	x := 1 // @d1
	defer func() {
		x = 2 // @d2
	}()
	use(x) // @u1
}

// T: x d1>u1 + ; d2>u1 -
func litNeverCalledWrite() {
	x := 1 // @d1
	f := func() {
		x = 2 // @d2
	}
	use(x) // @u1
	_ = f
}

// T: x d1>u1 + ; d2>u1 +
func litGoroutineWrite() {
	x := 1 // @d1
	go func() {
		x = 2 // @d2
	}()
	use(x) // @u1
}

// T: x d1>u1 + ; d2>u1 +
func litIIFEConditionalWrite() {
	x := 1 // @d1
	func() {
		if cond() {
			x = 2 // @d2
		}
	}()
	use(x) // @u1
}

// T: a d1>u1 + ; d1>u2 - ; d2>u2 + ; d1>u3 +
func litBodyFlow() {
	run(func() {
		a := 1 // @d1
		use(a) // @u1
		if cond() {
			a = 2 // @d2
			use(a) // @u2
		}
		use(a) // @u3
	})
}

func run(f func()) { f() }

// T: p d1>u1 +
func litParamCapture(p int) { // @d1
	f := func() {
		use(p) // @u1
	}
	f()
}

// T: a d1>u1 + ; d2>u1 - ; d2>u2 +
func litBodyOverwrite() {
	run(func() {
		a := 1 // @d1
		use(a) // @u1
		a = 2 // @d2
		use(a) // @u2
	})
}

// T: v d1>u0 + ; d2>u1 + ; d1>u1 -
func litLoopVarCopy(xs []int) {
	for _, v := range xs { // @d1
		v := v // @d2 @u0
		go func() {
			use(v) // @u1
		}()
	}
}

// T: a d1>u1 +
func singleStmt(a int) int { // @d1
	return a + 1 // @u1
}

// T: t d1>u1 +
func (t *T) singleStmtMethod() int { // @d1
	return t.f // @u1
}

// T: s.f d1>u1 - ; d2>u1 +
func fieldStructReassignThenWrite() {
	var s T
	s.f = 1 // @d1
	s = T{}
	s.f = 3 // @d2
	use(s.f) // @u1
}

// T: p.f d1>u1 ! ; d2>u1 +
func fieldLoopAdvance(p *T) {
	for p != nil {
		p.f = 1 // @d1
		p = p.a
		if p == nil {
			break
		}
		p.f = 2 // @d2
		use(p.f) // @u1
	}
}
