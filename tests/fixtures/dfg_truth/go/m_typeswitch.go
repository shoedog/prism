package matrix

// T: v d1>u1 + ; d1>u2 + ; x d0>u0 +
func typeSwitchAlias(x interface{}) { // @d0
	switch v := x.(type) { // @d1 @u0
	case int:
		use(v) // @u1
	case string:
		use(v) // @u2
	}
}

// T: v d0>u0 + ; d1>u1 + ; d0>u1 - ; d0>u2 + ; d1>u2 -
func typeSwitchSelf(v interface{}) { // @d0
	switch v := v.(type) { // @d1 @u0
	case int:
		use(v) // @u1
	}
	use(v) // @u2
}

// T: v d0>u1 - ; d1>u1 + ; d0>u2 + ; d1>u2 -
func typeSwitchIndependent(c interface{}) {
	v := 1 // @d0
	switch v := c.(type) { // @d1
	case int:
		use(v) // @u1
	}
	use(v) // @u2
}

// T: r d1>u1 + ; d2>u1 + ; d3>u1 +
func typeSwitchWritesOuter(x interface{}) {
	r := 0 // @d1
	switch x.(type) {
	case int:
		r = 1 // @d2
	case string:
		r = 2 // @d3
	}
	use(r) // @u1
}

// T: r d1>u1 - ; d2>u1 + ; d3>u1 + ; v d4>u2 + ; d4>u3 +
func typeSwitchDefault(x interface{}) {
	r := 0 // @d1
	switch v := x.(type) { // @d4
	case int:
		r = v // @d2 @u2
	default:
		use(v) // @u3
		r = 2 // @d3
	}
	use(r) // @u1
}
