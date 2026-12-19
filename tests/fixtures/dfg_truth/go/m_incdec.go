package matrix

// T: x d1>u0 + ; d1>u1 + ; d2>u1 +
func incInBranch(n int) {
	x := 0 // @d1
	if n > 0 {
		x++ // @d2 @u0
	}
	use(x) // @u1
}

// T: y d1>u0 + ; d1>u1 - ; d2>u1 +
func decStraight() {
	y := 10 // @d1
	y-- // @d2 @u0
	use(y) // @u1
}

// T: pos d1>u0 + ; d1>u1 + ; d2>u1 +
func incInLoop(xs []int) int {
	pos := 0 // @d1
	for _, v := range xs {
		if v > 0 {
			pos++ // @d2 @u0
		}
	}
	return pos // @u1
}

// T: i d1>u1 + ; d2>u1 + ; d1>u2 + ; d2>u2 +
func incWhileIndex(xs []int) {
	i := 0 // @d1
	for i < len(xs) { // @u2
		use(xs[i]) // @u1
		i++ // @d2
	}
}

// T: p.f d1>u0 + ; d1>u1 - ; d2>u1 +
func incField(p *T) {
	p.f = 1 // @d1
	p.f++ // @d2 @u0
	use(p.f) // @u1
}

// T: z d1>u0 + ; d1>u1 - ; d2>u1 +
func compoundStraight() {
	z := 1 // @d1
	z += 2 // @d2 @u0
	use(z) // @u1
}

// T: i d1>u1 + ; d2>u1 - ; d3>u1 +
func incThenAssign() {
	i := 0 // @d1
	if cond() {
		i++ // @d2
		i = 5 // @d3
	}
	use(i) // @u1
}
