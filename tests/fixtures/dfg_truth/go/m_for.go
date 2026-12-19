package matrix

// T: i d1>u1 +
func forBasic(n int) {
	for i := 0; i < n; i++ { // @d1
		use(i) // @u1
	}
}

// T: i d1>u2 + ; d3>u2 + ; d1>u3 + ; d2>u3 + ; d3>u3 + ; d1>u4 + ; d2>u4 + ; d2>u1 + ; d3>u1 +
func forInitNoPostContinue(n int) {
	for i := 1; i < n; { // @d1 @u1
		if cond() {
			i += 2 // @d2 @u2
			continue
		}
		use(i) // @u3
		i += 3 // @d3 @u4
	}
}

// T: c d0>u1 - ; d1>u1 + ; d2>u1 + ; d2>u3 + ; d0>u3 -
func forInitAssignOuterContinue(n int) {
	c := 0 // @d0
	for c = 1; c < n; { // @d1 @u3
		use(c) // @u1
		if cond() {
			c = get() // @d2
			continue
		}
	}
}

// T: x d1>u1 + ; d2>u1 + ; d1>u2 + ; d2>u2 +
func forLoopCarried(n int) {
	x := 0 // @d1
	for i := 0; i < n; i++ {
		use(x) // @u1
		x = i // @d2
	}
	use(x) // @u2
}

// T: i d1>u1 +
func forPostAssign(n int) {
	for i := 0; i < n; i = get() { // @d1
		use(i) // @u1
	}
}

// T: x d1>u1 - ; d2>u1 + ; d1>u2 + ; d2>u2 +
func forInfiniteBreak() {
	x := 0 // @d1
	for {
		use(x) // @u2
		x = get() // @d2
		if x > 3 {
			break
		}
	}
	use(x) // @u1
}

// T: x d1>u1 + ; d2>u1 + ; d1>u2 + ; d2>u2 +
func forWhile() {
	x := 0 // @d1
	for x < 10 { // @u2
		x = get() // @d2
	}
	use(x) // @u1
}

// T: x d1>u1 + ; d2>u1 - ; d3>u1 + ; d2>u2 + ; d3>u2 - ; d1>u2 -
func forNestedBreakInner(n int) {
	x := 0 // @d1
	for i := 0; i < n; i++ {
		for j := 0; j < n; j++ {
			x = 1 // @d2
			if cond() {
				break
			}
			use(x) // @u2
		}
		x = 3 // @d3
	}
	use(x) // @u1
}

// T: x d1>u1 + ; d2>u1 + ; d3>u1 + ; d3>u2 + ; d1>u2 - ; d2>u2 -
func forContinueSkipsKill(n int) {
	x := 0 // @d1
	for i := 0; i < n; i++ {
		use(x) // @u1
		x = 1 // @d2
		if cond() {
			continue
		}
		x = 2 // @d3
		use(x) // @u2
	}
}

// T: i d1>u1 - ; d2>u1 + ; d1>u0 + ; d2>u0 -
func forTwoLoopsSameIndex(n int) {
	for i := 0; i < n; i++ { // @d1
		if cond() {
			continue
		}
		use(i) // @u0
	}
	for i := 0; i < n; i++ { // @d2
		use(i) // @u1
	}
}

// T: s d1>u1 + ; d1>u2 + ; d2>u2 +
func forAccumulate(xs []int) int {
	s := 0 // @d1
	for i := 0; i < len(xs); i++ {
		s = s + xs[i] // @d2 @u1
	}
	return s // @u2
}

// T: c d1>u1 + ; d2>u1 ~ ; d2>u3 +
func forPostIncContinue(n int) {
	for c := 1; c < n; c++ { // @d1 @u3
		use(c) // @u1
		if cond() {
			c = get() // @d2
			continue
		}
	}
}
