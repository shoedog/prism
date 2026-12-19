package matrix

// T: x d1>u1 + ; d2>u1 + ; d3>u1 + ; d1>u2 - ; d2>u2 - ; d3>u2 +
func labelBreakOuter(n int) {
	x := 0 // @d1
outer:
	for i := 0; i < n; i++ {
		for j := 0; j < n; j++ {
			if cond() {
				x = 1 // @d2
				break outer
			}
			x = 2 // @d3
			use(x) // @u2
		}
	}
	use(x) // @u1
}

// T: x d1>u1 + ; d2>u1 + ; d3>u1 - ; d4>u1 + ; d3>u2 + ; d2>u2 - ; d1>u2 - ; d4>u2 -
func labelContinueOuter(n int) {
	x := 0 // @d1
outer:
	for i := 0; i < n; i++ {
		use(x) // @u1
		for j := 0; j < n; j++ {
			x = 1 // @d2
			if cond() {
				continue outer
			}
			x = 2 // @d3
			use(x) // @u2
		}
		x = 0 // @d4
	}
}

// T: x d1>u1 + ; d2>u1 + ; d3>u1 +
func labelBreakFromSwitchInLoop(xs []int) {
	x := 0 // @d1
loop:
	for _, v := range xs {
		switch v {
		case 1:
			x = 1 // @d2
			break loop
		case 2:
			x = 2 // @d3
		}
	}
	use(x) // @u1
}

// T: x d1>u1 - ; d2>u1 + ; d3>u1 - ; d4>u1 +
func labelBreakFromSelectInLoop(done chan bool, ch chan int) {
	x := 0 // @d1
loop:
	for {
		select {
		case <-done:
			x = 1 // @d2
			break loop
		case v := <-ch:
			x = v // @d3
			use(x)
			x = 9 // @d4
		}
		if cond() {
			break
		}
	}
	use(x) // @u1
}
