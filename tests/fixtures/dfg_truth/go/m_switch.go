package matrix

// T: x d1>u1 - ; d2>u1 + ; d3>u1 + ; d4>u1 +
func switchAllWriteDefault(n int) {
	x := 0 // @d1
	switch n {
	case 1:
		x = 1 // @d2
	case 2:
		x = 2 // @d3
	default:
		x = 3 // @d4
	}
	use(x) // @u1
}

// T: x d1>u1 + ; d2>u1 + ; d3>u1 +
func switchNoDefault(n int) {
	x := 0 // @d1
	switch n {
	case 1:
		x = 1 // @d2
	case 2:
		x = 2 // @d3
	}
	use(x) // @u1
}

// T: x d1>u1 + ; d2>u1 + ; d3>u1 - ; d1>u2 + ; d2>u2 - ; d3>u2 + ; d1>u3 + ; d2>u3 - ; d3>u3 -
func switchFallthrough(n int) {
	x := 0 // @d1
	switch n {
	case 1:
		x = 1 // @d2
		fallthrough
	case 2:
		use(x) // @u1
		x = 2 // @d3
	case 3:
		use(x) // @u3
	}
	use(x) // @u2
}

// T: x d1>u1 + ; d2>u1 - ; d1>u2 + ; d2>u2 +
func switchNoFallthrough(n int) {
	x := 0 // @d1
	switch n {
	case 1:
		x = 1 // @d2
	case 2:
		use(x) // @u1
	}
	use(x) // @u2
}

// T: x d1>u1 - ; d2>u1 + ; d1>u2 + ; d2>u2 -
func switchInitShadow() {
	x := 0 // @d1
	switch x := get(); x { // @d2
	case 1:
		use(x) // @u1
	}
	use(x) // @u2
}

// T: x d1>u1 + ; d2>u1 + ; d3>u1 - ; d1>u2 - ; d2>u2 - ; d3>u2 +
func switchTagless(n int) {
	x := 0 // @d1
	switch {
	case n > 1:
		x = 1 // @d2
	case n > 0:
		x = 2 // @d3
		use(x) // @u2
		return
	}
	use(x) // @u1
}

// T: x d1>u1 + ; d2>u1 + ; d3>u1 +
func switchBreakInCase(n int) {
	x := 0 // @d1
	switch n {
	case 1:
		x = 1 // @d2
		if cond() {
			break
		}
		x = 2 // @d3
	}
	use(x) // @u1
}

// T: x d1>u1 + ; d2>u1 + ; d3>u1 + ; d1>u2 + ; d2>u2 + ; d3>u2 +
func switchInForContinue(xs []int) {
	x := 0 // @d1
	for _, v := range xs {
		use(x) // @u1
		switch v {
		case 1:
			x = 1 // @d2
			continue
		case 2:
			x = 2 // @d3
		}
		use(x) // @u2
	}
}

// T: x d1>u1 - ; d2>u1 + ; d3>u1 + ; d4>u1 +
func switchDefaultFirst(n int) {
	x := 0 // @d1
	switch n {
	default:
		x = 3 // @d4
	case 1:
		x = 1 // @d2
	case 2:
		x = 2 // @d3
	}
	use(x) // @u1
}

// T: x d1>u1 + ; d2>u1 + ; d3>u1 - ; d1>u2 - ; d2>u2 - ; d3>u2 +
func switchCaseListMulti(n int) {
	x := 0 // @d1
	switch n {
	case 1, 2:
		x = 1 // @d2
	case 3:
		x = 2 // @d3
		use(x) // @u2
		return
	}
	use(x) // @u1
}
