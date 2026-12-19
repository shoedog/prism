package matrix

// T: v d1>u1 + ; x d0>u2 + ; ch d9>u9 +
func selectBasic(ch chan int, out chan int) { // @d9
	x := 1 // @d0
	select {
	case v := <-ch: // @d1 @u9
		use(v) // @u1
	case out <- x: // @u2
	default:
	}
}

// T: v d0>u1 + ; d1>u1 + ; d1>u2 + ; d0>u2 -
func selectAssignOuter(ch chan int) {
	v := 0 // @d0
	select {
	case v = <-ch: // @d1
		use(v) // @u2
	default:
	}
	use(v) // @u1
}

// T: x d1>u1 - ; d2>u1 + ; d3>u1 +
func selectBreakExitsSelectOnly(done chan bool, ch chan int) {
	x := 0 // @d1
	for i := 0; i < 3; i++ {
		select {
		case <-done:
			x = 1 // @d2
			break
		case v := <-ch:
			x = v // @d3
		}
		use(x) // @u1
	}
}

// T: x d1>u1 - ; d2>u1 + ; d3>u1 +
func selectAllWriteNoDefault(a, b chan int) {
	x := 0 // @d1
	select {
	case <-a:
		x = 1 // @d2
	case <-b:
		x = 2 // @d3
	}
	use(x) // @u1
}

// T: v d1>u1 + ; ok d1>u2 +
func selectRecvOk(ch chan int) {
	select {
	case v, ok := <-ch: // @d1
		use(v) // @u1
		use(ok) // @u2
	}
}
