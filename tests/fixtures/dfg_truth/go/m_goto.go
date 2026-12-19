package matrix

// T: i d1>u1 + ; d2>u1 + ; d1>u2 + ; d2>u2 +
func gotoBackLoop(n int) {
	i := 0 // @d1
loop:
	if i < n { // @u2
		use(i) // @u1
		i = i + 1 // @d2
		goto loop
	}
}

// T: x d1>u1 + ; d2>u1 +
func gotoForwardSkipsKill() {
	x := 1 // @d1
	if cond() {
		goto done
	}
	x = 2 // @d2
done:
	use(x) // @u1
}

// T: x d1>u1 - ; d2>u1 + ; d3>u1 +
func gotoBothWrite() {
	x := 1 // @d1
	if cond() {
		x = 3 // @d3
		goto done
	}
	x = 2 // @d2
done:
	use(x) // @u1
}

// T: x d1>u1 + ; d2>u1 + ; d2>u2 + ; d1>u2 -
func gotoRetry() {
	x := 0 // @d1
retry:
	use(x) // @u1
	x = get() // @d2
	if x < 0 { // @u2
		goto retry
	}
}
