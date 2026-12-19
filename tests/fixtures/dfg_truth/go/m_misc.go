package matrix

// T: n d1>u1 + ; d2>u1 +
func namedResultBare(c bool) (n int) { // @d1
	if c {
		n = 1 // @d2
	}
	use(n) // @u1
	return
}

// T: x d1>u1 + ; d2>u1 -
func loopReturnTerminator() {
	x := 0 // @d1
	for i := 0; i < 3; i++ {
		if cond() {
			x = 1 // @d2
			return
		}
	}
	use(x) // @u1
}

// T: a d1>u1 + ; x d2>u2 +
func multiLineCall() {
	a := 1 // @d1
	x := get2( // @d2
		a, // @u1
		2,
	)
	use(x) // @u2
}

func get2(a, b int) int { return a + b }

// T: x d1>u1 + ; t d2>u2 +
func compositeLiteral() {
	x := 1 // @d1
	t := T{ // @d2
		f: x, // @u1
	}
	use(t) // @u2
}

// T: a d1>u1 + ; err d1>u2 + ; b d2>u3 + ; err d2>u4 + ; err d1>u4 - ; a d1>u5 +
func elseIfInitChain() error {
	if a, err := get(), geterr(); err != nil { // @d1
		use(a) // @u1
		return err // @u2
	} else if b, err := get(), geterr(); err != nil { // @d2
		use(b) // @u3
		return err // @u4
	} else {
		use(a, b) // @u5
	}
	return nil
}

// T: x d1>u1 + ; d2>u1 +
func breakInIfElseInFor() {
	x := 0 // @d1
	for {
		if cond() {
			x = 1 // @d2
			break
		} else {
			break
		}
	}
	use(x) // @u1
}

// T: f d1>u1 +
func methodValue() {
	t := mk()
	f := t.M // @d1
	f() // @u1
}

// T: x d1>u1 + ; d2>u1 + ; d3>u1 + ; d1>u2 - ; d2>u2 + ; d3>u2 -
func forRangeLabeledContinueInSwitch(xs []int) {
	x := 0 // @d1
next:
	for _, v := range xs {
		use(x) // @u1
		switch v {
		case 1:
			x = 7 // @d2
			use(x) // @u2
			continue next
		}
		x = 0 // @d3
	}
}

// T: x d1>u1 + ; d2>u1 ?
func exitTerminator() {
	x := 0 // @d1
	if cond() {
		x = 1 // @d2
		fatal()
	}
	use(x) // @u1
}

func fatal() { panic("x") }

// T: a d1>u1 + ; d2>u1 - ; d2>u2 +
func sameLineSemicolon() {
	a := 1 // @d1
	b := a; a = 2 // @u1 @d2
	use(a, b) // @u2
}
