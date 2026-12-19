package matrix

// T: i d1>u1 + ; v d1>u2 + ; xs d0>u0 +
func rangeBasic(xs []int) { // @d0
	for i, v := range xs { // @d1 @u0
		use(i) // @u1
		use(v) // @u2
	}
}

// T: i d1>u1 + ; d1>u2 - ; d2>u2 + ; d2>u1 -
func rangeTwoLoops(a, b []int) {
	for i := range a { // @d1
		if cond() {
			continue
		}
		use(i) // @u1
	}
	for i := range b { // @d2
		use(i) // @u2
	}
}

// T: i d0>u1 + ; d1>u1 + ; d1>u2 + ; d0>u2 -
func rangeAssignOuter(xs []int) {
	var i int // @d0
	for i = range xs { // @d1
		use(i) // @u2
	}
	use(i) // @u1
}

// T: last d1>u1 + ; d2>u1 +
func rangeBodyDefAfter(xs []int) {
	last := -1 // @d1
	for _, v := range xs {
		last = v // @d2
	}
	use(last) // @u1
}

// T: v d1>u0 + ; d1>u1 - ; d2>u1 +
func rangeValueRewrite(xs []int) {
	for _, v := range xs { // @d1
		v = v * 2 // @d2 @u0
		use(v) // @u1
	}
}

// T: k d1>u1 + ; d1>u2 - ; d2>u2 + ; d2>u1 - ; v d2>u3 +
func rangeMapNested(m map[string][]int) {
	for k, vs := range m { // @d1
		use(k) // @u1
		for k, v := range vs { // @d2
			use(k) // @u2
			use(v) // @u3
		}
	}
}

// T: i d1>u1 +
func rangeInt() {
	for i := range 10 { // @d1
		use(i) // @u1
	}
}

// T: x d1>u1 + ; d2>u1 + ; d3>u1 - ; d1>u2 + ; d2>u2 + ; d3>u2 +
func rangeBreakContinue(xs []int) {
	x := 0 // @d1
	for _, v := range xs {
		use(x) // @u1
		if v == 1 {
			x = 5 // @d2
			continue
		}
		if v == 2 {
			x = 6 // @d3
			break
		}
	}
	use(x) // @u2
}

// T: ch d0>u0 + ; v d1>u1 +
func rangeChan(ch chan int) { // @d0
	for v := range ch { // @d1 @u0
		use(v) // @u1
	}
}
