package matrix

// T: x d1>u1 +
func closureReadsOuter() {
	x := 1 // @d1
	f := func() {
		use(x) // @u1
	}
	f()
}

// T: x d1>u1 - ; d2>u1 +
func closureWritesOuterCalled() {
	x := 1 // @d1
	f := func() {
		x = 2 // @d2
	}
	f()
	use(x) // @u1
}

// T: v d1>u1 - ; d2>u1 + ; d1>u2 +
func closureParamShadow() {
	v := 1 // @d1
	func(v int) { // @d2
		use(v) // @u1
	}(2)
	use(v) // @u2
}

// T: y d1>u1 + ; x d2>u2 +
func closureIIFEResult() {
	x := func() int { // @d2
		y := 1 // @d1
		return y // @u1
	}()
	use(x) // @u2
}

// T: x d1>u1 + ; d2>u1 +
func closureGoroutine() {
	x := 1 // @d1
	go func() {
		use(x) // @u1
	}()
	x = 2 // @d2
}

// T: x d1>u1 + ; d2>u1 - ; d2>u2 + ; d1>u2 -
func closureLocalShadow() {
	x := 1 // @d1
	f := func() {
		x := 2 // @d2
		use(x) // @u2
	}
	f()
	use(x) // @u1
}

// T: err d1>u2 + ; d2>u1 + ; d2>u2 ~ ; d0>u2 -
func closureReturnOrdinary() {
	var err error // @d0
	_, err = func() (int, error) { // @d1
		err := geterr() // @d2
		return 1, err // @u1
	}()
	use(err) // @u2
}

// T: x d1>u1 + ; d2>u1 + ; d1>u2 + ; d2>u2 +
func closureCallbackSync(xs []int) {
	x := 0 // @d1
	each(xs, func(v int) {
		use(x) // @u1
		x = v // @d2
	})
	use(x) // @u2
}

func each(xs []int, f func(int)) {
	for _, v := range xs {
		f(v)
	}
}

// T: a d1>u1 + ; v d2>u2 +
func closureArgToFormal() {
	a := 1 // @d1
	func(v int) { // @d2
		use(v) // @u2
	}(a) // @u1
}

// T: i d1>u1 +
func closureCapturesLoopVar(n int) {
	for i := 0; i < n; i++ { // @d1
		go func() {
			use(i) // @u1
		}()
	}
}
