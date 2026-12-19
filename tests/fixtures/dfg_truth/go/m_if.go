package matrix

// T: x d1>u1 - ; d2>u1 + ; d3>u1 +
func ifElseBoth() {
	x := 0 // @d1
	if cond() {
		x = 1 // @d2
	} else {
		x = 2 // @d3
	}
	use(x) // @u1
}

// T: x d1>u1 + ; d2>u1 +
func ifNoElse() {
	x := 0 // @d1
	if cond() {
		x = 1 // @d2
	}
	use(x) // @u1
}

// T: x d1>u1 + ; d2>u1 + ; d3>u1 +
func ifElseIfNoFinalElse(n int) {
	x := 0 // @d1
	if n == 1 {
		x = 1 // @d2
	} else if n == 2 {
		x = 2 // @d3
	}
	use(x) // @u1
}

// T: x d1>u1 - ; d2>u1 + ; d3>u1 + ; d4>u1 +
func ifElseIfElse(n int) {
	x := 0 // @d1
	if n == 1 {
		x = 1 // @d2
	} else if n == 2 {
		x = 2 // @d3
	} else {
		x = 3 // @d4
	}
	use(x) // @u1
}

// T: x d1>u1 + ; d2>u1 - ; d1>u2 - ; d2>u2 +
func ifThenReturn() {
	x := 0 // @d1
	if cond() {
		x = 1 // @d2
		use(x) // @u2
		return
	}
	use(x) // @u1
}

// T: x d1>u1 - ; d1>u2 - ; d2>u1 + ; d2>u2 + ; d1>u3 + ; d2>u3 -
func ifInitShadow() {
	x := 0 // @d1
	if x := get(); x > 0 { // @d2
		use(x) // @u1
	} else {
		use(x) // @u2
	}
	use(x) // @u3
}

// T: x d1>u1 - ; d2>u1 + ; d1>u2 - ; d2>u2 +
func ifInitAssignOuter() {
	x := 0 // @d1
	if x = get(); x > 0 { // @d2
		use(x) // @u1
	}
	use(x) // @u2
}

// T: v d1>u1 +
func ifInitCommaOk(m map[int]int) {
	if v, ok := m[1]; ok { // @d1
		use(v) // @u1
	}
}

// T: x d1>u1 + ; d2>u1 - ; d3>u1 + ; d2>u2 + ; d1>u2 -
func nestedIf(a, b bool) {
	x := 0 // @d1
	if a {
		x = 1 // @d2
		if b {
			use(x) // @u2
			x = 2 // @d3
		} else {
			return
		}
	}
	use(x) // @u1
}

// T: x d1>u1 + ; d2>u1 - ; d1>u2 + ; d2>u2 -
func ifPanicTerminator() {
	x := 0 // @d1
	if cond() {
		x = 1 // @d2
		panic("boom")
	}
	use(x) // @u1
	use(x) // @u2
}

// T: err d1>u1 + ; d1>u2 - ; d2>u2 + ; d2>u3 + ; d1>u3 -
func errChain() error {
	a, err := get(), geterr() // @d1
	if err != nil { // @u1
		return err
	}
	b, err := get(), geterr() // @d2
	if err != nil { // @u2
		return err
	}
	use(a, b)
	return err // @u3
}

// T: err d1>u3 + ; d2>u2 + ; d2>u3 - ; d1>u1 - ; d1>u2 -
func errIfInitShadow() error {
	var err error // @d1
	if err := geterr(); err != nil { // @d2 @u1
		return err // @u2
	}
	return err // @u3
}
