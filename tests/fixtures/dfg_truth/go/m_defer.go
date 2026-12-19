package matrix

// T: x d1>u1 + ; d2>u1 -
func deferArgsEager() {
	x := 1 // @d1
	defer use(x) // @u1
	x = 2 // @d2
	use()
}

// T: x d1>u1 - ; d2>u1 +
func deferClosureLate() {
	x := 1 // @d1
	defer func() {
		use(x) // @u1
	}()
	x = 2 // @d2
	use()
}

// T: err d1>u1 + ; d2>u1 +
func deferNamedResult() (err error) { // @d1
	defer func() {
		if err != nil { // @u1
			use(err)
		}
	}()
	err = geterr() // @d2
	return err
}

// T: n d1>u1 + ; d2>u1 - ; d1>u0 +
func deferWritesNamedResult() (n int) {
	defer func() {
		n = n * 2 // @d2 @u0
	}()
	n = 1 // @d1
	return n // @u1
}

// T: x d1>u1 + ; d2>u1 + ; d2>u2 + ; d1>u2 +
func deferInLoop(xs []int) {
	x := 0 // @d1
	for _, v := range xs {
		defer use(x) // @u1
		x = v // @d2
	}
	use(x) // @u2
}

// T: t.f d1>u1 + ; d2>u1 +
func deferMethodPtrRecv() {
	t := mk()
	t.f = 1 // @d1
	defer t.M() // @u1
	t.f = 2 // @d2
}
