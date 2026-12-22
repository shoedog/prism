package matrix

// Rows added by the A1 design-review fold (round 1): writes inside function literals.
// Where it is possible the def tagged dK writes the constant K, so the value read at a use
// names the def that reached it; the run-time values are in fixtures/truth2.out.txt.

var pkgX int
var pkgCb func()

func ignore(func())            {}
func keep(f func())            { pkgCb = f }
func chanOf(f func()) chan int { f(); return nil }
func idx(f func()) int         { f(); return 0 }
func one(int) int              { return 1 }

// ---- the four findings of the review ----

// T: x d1>u1 - ; d2>u1 +
func lit2SelectSendOperand(ch chan int) {
	x := 1 // @d1
	select {
	case ch <- func() int { x = 2; return 0 }(): // @d2
	default:
		use(x) // @u1
	}
}

// T: x d1>u1 - ; d2>u1 +
func lit2SelectSendOperandLater(ch chan int) {
	x := 1 // @d1
	select {
	default:
		use(x) // @u1
	case ch <- func() int { x = 2; return 0 }(): // @d2
	}
}

// T: x d1>u1 - ; d2>u1 +
func lit2SelectRecvChanOperand() {
	x := 1 // @d1
	select {
	case <-chanOf(func() {
		x = 2 // @d2
	}):
	default:
		use(x) // @u1
	}
}

// T: x d1>u1 + ; d2>u1 -
func lit2SelectRecvLHS(ch chan int) {
	x := 1 // @d1
	a := make([]int, 1)
	select {
	case a[idx(func() {
		x = 2 // @d2
	})] = <-ch:
	default:
		use(x) // @u1
	}
	use(a)
}

// T: pkgX d1>u1 ! ; d2>u1 +
func lit2EscapedPkgAcrossActivations(store bool) {
	if store {
		pkgCb = func() {
			pkgX = 2 // @d2
		}
		return
	}
	pkgX = 1 // @d1
	pkgCb()
	use(pkgX) // @u1
}

// T: pkgX d1>u1 !
func lit2PkgReadBeforeCreation() {
	pkgX = 1 // @d1
	use(pkgX) // @u1
	go func() {
		pkgX = 2
	}()
}

// T: x d0>u1 - ; d1>u1 + ; d2>u1 -
func lit2StoredLocalOtherArm(store bool) {
	x := 0 // @d0
	if store {
		pkgCb = func() {
			x = 2 // @d2
		}
		return
	}
	x = 1 // @d1
	pkgCb()
	use(x) // @u1
}

// T: x d1>u1 ?
func lit2PtrFormalWrite() {
	x := 1 // @d1
	func(p *int) {
		*p = 2
	}(&x)
	use(x) // @u1
}

// T: s d0>u1 + ; s.f d1>u1 - ; d2>u1 +
func lit2RecallFieldIIFE() {
	var s T // @d0
	s.f = 1 // @d1
	func() {
		s.f = 2 // @d2
	}()
	use(s) // @u1
}

// T: t.f d1>u1 - ; d2>u1 +
func lit2RecallReceiver() {
	var t T
	t.f = 1 // @d1
	func() {
		t.f = 2 // @d2
	}()
	t.V() // @u1
}

// T: s.f d1>u1 +
func lit2RecallBeforeCreation() {
	var s T
	s.f = 1 // @d1
	use(s) // @u1
	go func() {
		s.f = 2
	}()
}

// ---- execution and escape ----

// T: x d1>u1 - ; d2>u1 +
func lit2IIFEUnconditional() {
	x := 1 // @d1
	func() {
		x = 2 // @d2
	}()
	use(x) // @u1
}

// T: x d1>u1 - ; d2>u1 +
func lit2IIFEParenthesized() {
	x := 1 // @d1
	(func() {
		x = 2 // @d2
	})()
	use(x) // @u1
}

// T: x d1>u1 + ; d2>u1 -
func lit2CallbackIgnored() {
	x := 1 // @d1
	ignore(func() {
		x = 2 // @d2
	})
	use(x) // @u1
}

// T: x d1>u1 + ; d2>u1 - ; d1>u2 - ; d2>u2 +
func lit2CallbackRetained() {
	x := 1 // @d1
	keep(func() {
		x = 2 // @d2
	})
	use(x) // @u1
	pkgCb()
	use(x) // @u2
}

// T: x d1>u1 + ; d2>u1 -
func lit2ReturnedLiteral() func() {
	x := 1 // @d1
	f := func() {
		x = 2 // @d2
	}
	use(x) // @u1
	return f
}

// T: x d1>u1 + ; d2>u1 - ; d1>u2 - ; d2>u2 +
func lit2StoredInSlice() {
	x := 1 // @d1
	fs := []func(){func() {
		x = 2 // @d2
	}}
	use(x) // @u1
	fs[0]()
	use(x) // @u2
}

// T: x d1>u1 + ; d2>u1 - ; d1>u2 - ; d2>u2 +
func lit2SentOnChannel() {
	x := 1 // @d1
	ch := make(chan func(), 1)
	ch <- func() {
		x = 2 // @d2
	}
	use(x) // @u1
	(<-ch)()
	use(x) // @u2
}

// T: x d1>u1 + ; d2>u1 -
func lit2SavedCalledUnderDefer() {
	x := 1 // @d1
	f := func() {
		x = 2 // @d2
	}
	defer f()
	use(x) // @u1
}

// T: x d1>u1 - ; d2>u1 +
func lit2SavedCalledUnderGoSync() {
	x := 1 // @d1
	done := make(chan struct{})
	f := func() {
		x = 2 // @d2
		close(done)
	}
	go f()
	<-done
	use(x) // @u1
}

// T: x d1>u1 + ; d2>u1 - ; d1>u2 - ; d2>u2 +
func lit2GoroutineGated() {
	x := 1 // @d1
	start := make(chan struct{})
	done := make(chan struct{})
	go func() {
		<-start
		x = 2 // @d2
		close(done)
	}()
	use(x) // @u1
	close(start)
	<-done
	use(x) // @u2
}

// T: x d1>u1 + ; d2>u1 -
func lit2NestedNeverCalled() {
	x := 1 // @d1
	f := func() {
		g := func() {
			x = 2 // @d2
		}
		_ = g
	}
	f()
	use(x) // @u1
}

// T: x d1>u1 + ; d2>u1 +
func lit2SiblingLiterals() {
	x := 1 // @d1
	w := func() {
		x = 2 // @d2
	}
	r := func() {
		use(x) // @u1
	}
	r()
	w()
	r()
}

// T: y d1>u1 - ; d2>u1 +
func lit2ChildWritesParentLocal() {
	run(func() {
		y := 1 // @d1
		func() {
			y = 2 // @d2
		}()
		use(y) // @u1
	})
}

// T: n d1>u1 + ; d2>u1 - ; d1>u2 + ; d2>u2 -
func lit2NamedResultDefer() (n int) {
	defer func() {
		n = 2 // @d2
	}()
	n = 1 // @d1
	use(n) // @u1
	return n // @u2
}

// T: x d1>u1 - ; d2>u1 + ; d1>u2 + ; d2>u2 -
func lit2DeferLIFO() {
	x := 1 // @d1
	defer func() {
		use(x) // @u1
	}()
	defer func() {
		x = 2 // @d2
	}()
	use(x) // @u2
}

// T: n d1>u1 + ; d2>u1 -
func lit2PanicRecover() (n int) {
	n = 1 // @d1
	defer func() {
		if r := recover(); r != nil {
			n = 2 // @d2
		}
	}()
	use(n) // @u1
	panic("lit2")
}

// ---- control flow ----

// T: x d1>u1 - ; d2>u1 +
func lit2SwitchCaseExpr(k int) {
	x := 1 // @d1
	switch {
	case k == func() int { x = 2; return 0 }(): // @d2
		use(k)
	case k > 3:
		use(x) // @u1
	}
}

// T: x d1>u1 - ; d2>u1 +
func lit2SwitchDefaultFirst(k int) {
	x := 1 // @d1
	switch {
	default:
		use(x) // @u1
	case k == func() int { x = 2; return 0 }(): // @d2
		use(k)
	}
}

// T: x d1>u1 - ; d2>u1 + ; d1>u2 + ; d2>u2 +
func lit2ShortCircuitCond() {
	x := 1 // @d1
	if cond() && func() bool { x = 2; return true }() { // @d2
		use(x) // @u1
	}
	use(x) // @u2
}

// T: x d1>u1 + ; d2>u1 +
func lit2LoopBackEdge(n int) {
	x := 1 // @d1
	for i := 0; i < n; i++ {
		use(x) // @u1
		run(func() {
			x = 2 // @d2
		})
	}
}

// T: x d1>u1 - ; d2>u1 +
func lit2LoopPostRead(n int) {
	x := 1 // @d1
	for i := 0; i < n; i += one(x) { // @u1
		run(func() {
			x = 2 // @d2
		})
	}
}

// T: x d1>u1 + ; d2>u1 - ; d1>u2 - ; d2>u2 +
func lit2LoopFreshVar(n int) {
	for i := 0; i < n; i++ {
		x := 10 + i // @d1
		use(x) // @u1
		run(func() {
			x = 2 // @d2
		})
		use(x) // @u2
	}
}

// T: x d1>u1 + ; d2>u1 +
func lit2BranchBypass() {
	x := 1 // @d1
	if cond() {
		run(func() {
			x = 2 // @d2
		})
	}
	use(x) // @u1
}

// T: x d1>u1 - ; d2>u1 +
func lit2GotoReadAfterWrite() {
	x := 1 // @d1
	goto body
read:
	use(x) // @u1
	return
body:
	run(func() {
		x = 2 // @d2
	})
	goto read
}

// T: x d1>u1 - ; d2>u1 +
func lit2SameLineCreateThenRead() {
	x := 1 // @d1
	run(func() { x = 2 }); use(x) // @d2 @u1
}

// T: x d1>u1 + ; d2>u1 -
func lit2SameLineReadThenCreate() {
	x := 1 // @d1
	use(x); run(func() { x = 2 }) // @d2 @u1
}

// T: x d1>u1 ! ; d2>u1 +
func lit2SameStmtArgOrder() {
	x := 1 // @d1
	use(x, func() int { x = 2; return 0 }()) // @d2 @u1
}

// T: x d1>u1 - ; d2>u1 + ; d3>u1 -
func lit2DirectWriteAfterCreation() {
	x := 1 // @d1
	f := func() {
		x = 2 // @d2
	}
	x = 3 // @d3
	f()
	use(x) // @u1
}

// T: x d1>u1 + ; d2>u1 -
func lit2ExclusiveArms() {
	x := 1 // @d1
	if cond() {
		go func() {
			x = 2 // @d2
		}()
	} else {
		use(x) // @u1
	}
}

// T: x d1>u1 + ; d2>u1 -
func lit2ReadBeforeCreation() {
	x := 1 // @d1
	use(x) // @u1
	go func() {
		x = 2 // @d2
	}()
}

// T: x d1>u1 + ; d2>u1 - ; d1>u2 + ; d2>u2 -
func lit2ReadBeforeDefer() {
	x := 1 // @d1
	use(x) // @u1
	defer func() {
		x = 2 // @d2
	}()
	use(x) // @u2
}

// ---- storage forms of the write ----

// T: p.f d1>u1 - ; d2>u1 +
func lit2FieldWrite(p *T) {
	p.f = 1 // @d1
	run(func() {
		p.f = 2 // @d2
	})
	use(p.f) // @u1
}

// T: s.f d1>u1 + ; d2>u1 -
func lit2FieldReadBeforeCreation() {
	var s T
	s.f = 1 // @d1
	use(s.f) // @u1
	go func() {
		s.f = 2 // @d2
	}()
}

// T: s.f d1>u1 - ; s d2>u1 +
func lit2WholeWriteOverField() {
	var s T
	s.f = 1 // @d1
	run(func() {
		s = T{f: 2} // @d2
	})
	use(s.f) // @u1
}

// T: a d0>u1 + ; d1>u1 - ; d2>u1 +
func lit2IndexWrite() {
	a := make([]int, 1) // @d0
	a[0] = 1 // @d1
	run(func() {
		a[0] = 2 // @d2
	})
	use(a[0]) // @u1
}

// T: p d1>u1 - ; d2>u1 +
func lit2DerefWrite(p *int) {
	*p = 1 // @d1
	run(func() {
		*p = 2 // @d2
	})
	use(*p) // @u1
}

// T: x d1>u0 + ; d1>u1 - ; d2>u1 +
func lit2CompoundWrite() {
	x := 1 // @d1
	run(func() {
		x += 2 // @d2 @u0
	})
	use(x) // @u1
}

// T: x d1>u1 -
func lit2IncInLiteral() {
	x := 1 // @d1
	run(func() {
		x++
	})
	use(x) // @u1
}

// T: x d1>u1 - ; d3>u1 + ; y d2>u2 - ; d3>u2 +
func lit2MultiTargetWrite() {
	x := 1 // @d1
	y := 1 // @d2
	run(func() {
		x, y = 2, 3 // @d3
	})
	use(x) // @u1
	use(y) // @u2
}

// T: x d1>u1 -
func lit2RangeAssignInLiteral() {
	x := 1 // @d1
	run(func() {
		for _, x = range []int{7} {
		}
	})
	use(x) // @u1
}

// T: x d1>u1 -
func lit2RecvAssignInLiteral(ch chan int) {
	x := 1 // @d1
	run(func() {
		select {
		case x = <-ch:
		}
	})
	use(x) // @u1
}

// ---- controls: bindings declared inside the literal, bodies of one literal ----

// T: x d1>u1 + ; d2>u1 - ; d3>u1 - ; d3>u2 + ; d1>u2 -
func lit2ShadowLocalInLiteral() {
	x := 1 // @d1
	run(func() {
		x := 5 // @d2
		x = 6 // @d3
		use(x) // @u2
	})
	use(x) // @u1
}

// T: x d1>u1 + ; d3>u1 - ; d3>u2 + ; d1>u2 -
func lit2ShadowFormalInLiteral() {
	x := 1 // @d1
	func(x int) {
		x = 7 // @d3
		use(x) // @u2
	}(3)
	use(x) // @u1
}

// T: x d1>u1 + ; d3>u1 -
func lit2ShadowResultInLiteral() {
	x := 1 // @d1
	y := func() (x int) {
		x = 7 // @d3
		return
	}()
	use(x, y) // @u1
}

// T: a d1>u1 + ; d1>u2 - ; d2>u2 + ; d1>u3 + ; d2>u3 +
func lit2BodyFlow() {
	run(func() {
		a := 1 // @d1
		use(a) // @u1
		if cond() {
			a = 2 // @d2
			use(a) // @u2
		}
		use(a) // @u3
	})
}

// T: a d1>u1 + ; d2>u1 - ; d2>u2 + ; d1>u2 -
func lit2BodyOverwrite() {
	run(func() {
		a := 1 // @d1
		use(a) // @u1
		a = 2 // @d2
		use(a) // @u2
	})
}

// ---- rows added by the round-2 fold (write targets, promoted fields, binding lookup, placement) ----

type lit2Inner struct{ F int }
type lit2Outer struct {
	lit2Inner
	G int
}
type lit2Pair struct{ A, B int }

func ptrOf(p *int) *int { return p }

// T: x d1>u1 -
func lit2IncParenInLiteral() {
	x := 1 // @d1
	func() {
		(x)++
	}()
	use(x) // @u1
}

// T: x d1>u1 -
func lit2IncParenCommentInLiteral() {
	x := 1 // @d1
	func() {
		(/* c */ x)++
	}()
	use(x) // @u1
}

// T: x d1>u1 - ; d2>u1 +
func lit2AssignParenCommentInLiteral() {
	x := 1 // @d1
	func() {
		(/* c */ x) = 2 // @d2
	}()
	use(x) // @u1
}

// T: x d1>u1 -
func lit2UnclassifiedTargetInLiteral() {
	x := 1 // @d1
	run(func() {
		(*ptrOf(&x))++
	})
	use(x) // @u1
}

// T: x d1>u1 ?
func lit2PtrTakenInsideLiteral() {
	x := 1 // @d1
	func() {
		p := &x
		*p = 2
	}()
	use(x) // @u1
}

// T: ts.[] d1>u1 -
func lit2IncIndexedFieldInLiteral() {
	ts := []T{{}}
	ts[0].g = 1 // @d1
	run(func() {
		ts[0].g++
	})
	use(ts[0].g) // @u1
}

// T: s.F d1>u1 -
func lit2PromotedRecall() {
	var s lit2Outer
	s.F = 1 // @d1
	func() {
		s.lit2Inner.F = 2
	}()
	use(s) // @u1
}

// T: s.F d1>u1 -
func lit2PromotedField() {
	var s lit2Outer
	s.F = 1 // @d1
	func() {
		s.lit2Inner.F = 2
	}()
	use(s.F) // @u1
}

// T: s.lit2Inner.F d1>u1 -
func lit2PromotedReverse() {
	var s lit2Outer
	s.lit2Inner.F = 1 // @d1
	func() {
		s.F = 2
	}()
	use(s.lit2Inner.F) // @u1
}

// T: s.F d1>u1 -
func lit2PromotedWholeEmbedded() {
	var s lit2Outer
	s.F = 1 // @d1
	func() {
		s.lit2Inner = lit2Inner{F: 2}
	}()
	use(s.F) // @u1
}

// T: s.A d1>u1 + ; d1>u2 +
func lit2SiblingFieldsProved() {
	var s lit2Pair
	s.A = 1 // @d1
	run(func() {
		s.B = 2
	})
	use(s.A) // @u1
	use(s) // @u2
}

// T: s.f d1>u1 +
func lit2SiblingFieldsOtherFile() {
	var s T
	s.f = 1 // @d1
	run(func() {
		s.g = 2
	})
	use(s.f) // @u1
}

// T: x d1>u1 - ; d2>u1 +
func lit2SameLiteralSplitPlacement() {
	_ = func() int {
		x := 1 // @d1
		x = 2 // @d2
		return x }(); use() // @u1
}

// T: x d1>u1 +
func lit2LocalIncInLiteral() {
	x := 1 // @d1
	run(func() {
		x := 5
		x++
		use(x)
	})
	use(x) // @u1
}

// T: x d1>u1 +
func lit2LocalRangeInLiteral() {
	x := 1 // @d1
	run(func() {
		for _, x := range []int{7} {
			use(x)
		}
	})
	use(x) // @u1
}

// T: x d1>u1 - ; d2>u1 +
func lit2AssignBeforeLocalDecl() {
	x := 1 // @d1
	run(func() {
		x = 2 // @d2
		x := 5
		use(x)
	})
	use(x) // @u1
}

// T: s.f d1>u1 +
func lit2RecallLocalRootInLiteral() {
	var s T
	s.f = 1 // @d1
	run(func() {
		var s T
		s.f = 2
		use(s)
	})
	use(s) // @u1
}

// T: s.f d1>u1 -
func lit2RecallAssignBeforeLocalDecl() {
	var s T
	s.f = 1 // @d1
	run(func() {
		s.f = 2
		var s T
		use(s)
	})
	use(s) // @u1
}

// The next function holds no literal: it pins the direct kill of a `for` post statement (slice A7).

// T: x d1>u1 + ; d3>u1 -
func lit2ForPostDirectKill() {
	x := 1 // @d1
	for ; x == 1; x = 3 { // @d3
		use(x) // @u1
		break
	}
}
