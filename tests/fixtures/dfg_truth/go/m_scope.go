package matrix

// T: x d1>u1 - ; d2>u1 + ; d1>u2 + ; d2>u2 -
func scopeBlockShadow() {
	x := 1 // @d1
	{
		x := 2 // @d2
		use(x) // @u1
	}
	use(x) // @u2
}

// T: x d1>u0 + ; d1>u1 - ; d2>u1 + ; d1>u2 + ; d2>u2 -
func scopeShadowReadsOuter() {
	x := 1 // @d1
	if cond() {
		x := x + 1 // @d2 @u0
		use(x) // @u1
	}
	use(x) // @u2
}

// T: x d1>u0 + ; d1>u1 - ; d2>u1 + ; d2>u0 -
func scopeUseBeforeRedecl() {
	x := 1 // @d1
	{
		use(x) // @u0
		x := 2 // @d2
		use(x) // @u1
	}
}

// T: x d1>u1 - ; d2>u1 + ; d1>u0 +
func scopeMultiAssignReuse() {
	x := 1 // @d1
	x, y := 2, x // @d2 @u0
	use(x, y) // @u1
}

// T: a d1>u1 + ; b d1>u1 + ; a d2>u2 + ; b d2>u2 + ; a d1>u2 - ; b d1>u2 -
func scopeSwap() {
	a, b := 1, 2 // @d1
	a, b = b, a // @d2 @u1
	use(a, b) // @u2
}

// T: x d1>u1 + ; d2>u1 +
func scopeVarZero() {
	var x int // @d1
	if cond() {
		x = 1 // @d2
	}
	use(x) // @u1
}

// T: a d1>u1 + ; b d2>u2 +
func scopeVarGroup() {
	var (
		a = 1 // @d1
		b = a // @d2 @u1
	)
	use(b) // @u2
}

// T: x d1>u1 - ; d2>u1 +
func scopeCaseLocal(n int) {
	switch n {
	case 1:
		x := 1 // @d1
		use(x)
	case 2:
		x := 2 // @d2
		use(x) // @u1
	}
}
