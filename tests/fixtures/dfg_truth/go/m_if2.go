package matrix

// Rows added by the A2 design-review fold (round 1): header initializers that assign an existing
// variable (`if x = f(); x > 0`). `uh` tags a header line, `dN` a def; where it is possible the def
// tagged dN writes the constant N. Run-time values of the rows that are not obvious were confirmed
// with `go run` (lane evidence of #1089, outside the repository); the label each row gets under
// slice A2 was derived there by hand. Several functions are deliberately not gofmt-formatted
// (statements sharing a line, split headers); `go vet` is clean.

var pkgIf2 int
var keptIf2 func() int

func if2Pair() (int, int)       { return 1, 1 }
func if2Inc(v int) int          { return v + 1 }
func if2Deref(p *int) int       { return *p }
func if2Call(f func() int) int  { return f() }
func if2Keep(f func() int) bool { keptIf2 = f; return true }
func if2Any() interface{}       { return 0 }

// ---- group R: the folded certificate holds; the pair into the header line is dead ----

// T: x d1>uh - ; d2>u1 + ; d1>u1 - ; d2>u2 + ; d1>u2 - ; d2>uh ?
func if2Header() {
	x := 1 // @d1
	if x = get(); x > 0 { // @d2 @uh
		use(x) // @u1
	}
	use(x) // @u2
}

// T: x d1>uh - ; d1>u1 + ; d2>u2 + ; d1>u2 - ; d1>u3 + ; d2>u3 +
func if2ElseIf() {
	x := 1 // @d1
	if cond() {
		use(x) // @u1
	} else if x = get(); x > 0 { // @d2 @uh
		use(x) // @u2
	}
	use(x) // @u3
}

// T: ok d1>uh1 - ; d1>uh2 - ; d2>uh2 - ; d3>u1 + ; v d1>uh1 -
func if2ElseIfChain(m map[int]int) int {
	v, ok := 0, cond() // @d1
	if cond() {
		return 1
	} else if v, ok = m[1]; ok && v > 0 { // @d2 @uh1
		return v
	} else if v, ok = m[2]; ok { // @d3 @uh2
		use(ok) // @u1
		return v
	}
	return 0
}

// T: x d1>uh - ; d2>u1 + ; a d1>uh - ; d2>u1 +
func if2Parallel() {
	a, x := 1, 1 // @d1
	if a, x = if2Pair(); x > 0 { // @d2 @uh
		use(a, x) // @u1
	}
}

// T: ok d1>uh - ; d2>u1 +
func if2CommaOk(m map[int]int) {
	v, ok := 0, cond() // @d1
	if v, ok = m[1]; ok { // @d2 @uh
		use(v, ok) // @u1
	}
}

// T: err d0>uh - ; d1>uh - ; d2>u1 +
func if2NamedResult() (err error) { // @d0
	err = geterr() // @d1
	if err = geterr(); err != nil { // @d2 @uh
		return err // @u1
	}
	return
}

// T: err d0>uh - ; d1>u1 +
func if2NamedResultEntry() (err error) { // @d0
	if err = geterr(); err != nil { // @d1 @uh
		return err // @u1
	}
	return
}

// T: x d0>uh - ; d1>u1 +
func if2Formal(x int) { // @d0
	if x = get(); x > 0 { // @d1 @uh
		use(x) // @u1
	}
}

// T: x d1>uh - ; d3>uh - ; d4>uh - ; d2>u1 +
func if2Loop(n int) {
	x := 1 // @d1
	for i := 0; i < n; i++ {
		if x = get(); x > 0 { // @d2 @uh
			use(x) // @u1
			x = 4 // @d4
		}
		x = 3 // @d3
	}
}

// ---- group L: the pair into the header line is live; it must stay ----

// T: x d1>uh +
func if2RhsReads() {
	x := 1 // @d1
	if x = if2Inc(x); x > 0 { // @uh
		use(x)
	}
}

// T: x d1>uh +
func if2RhsAddr() {
	x := 1 // @d1
	if x = if2Deref(&x) + 1; x > 0 { // @uh
		use(x)
	}
}

// T: x d1>uh +
func if2RhsLiteralReads() {
	x := 1 // @d1
	if x = if2Call(func() int { return x }); x > 0 { // @uh
		use(x)
	}
}

// T: x d1>uh +
func if2Compound() {
	x := 1 // @d1
	if x += 1; x > 0 { // @uh
		use(x)
	}
}

// T: x d1>uh +
func if2ParallelIndexReads(a []int) {
	x := 1 // @d1
	if a[x], x = if2Pair(); x > 0 { // @uh
		use(a, x)
	}
}

// T: x d1>uh + ; y d1>uh +
func if2ParallelSwap() {
	x, y := 1, 2 // @d1
	if x, y = y, x; x > 0 { // @uh
		use(x, y)
	}
}

// T: x d1>uh +
func if2SiblingBefore() {
	x := 1 // @d1
	use(x); if x = get(); x > 0 { // @uh
		use(x)
	}
}

// T: x d1>uh +
func if2ElseIfSharedLine() {
	x := 1 // @d1
	if x > 5 { use(0) } else if x = get(); x > 0 { // @uh
		use(x)
	}
}

// T: x d1>uh - ; d3>uh +
func if2InlineLoop() {
	x := 1 // @d1
	if x = get(); x >= 0 { for x < 3 { // @uh
		x = 3 // @d3
	} }
}

// T: x d1>uh - ; d3>uh +
func if2InlineLabel() {
	x := 1 // @d1
	n := 0
	if x = get(); x >= 0 { again: use(x) // @uh
		if n == 0 {
			n++
			x = 3 // @d3
			goto again
		}
	}
}

// T: x d1>uh - ; d3>uh +
func if2InlineDefer() {
	x := 1 // @d1
	if x = get(); x == 0 { defer func() { use(x) }() // @uh
		x = 3 // @d3
		return
	}
}

// T: x d1>uh - ; d2>uh +
func if2LiteralWriterInGuard() {
	x := 1 // @d1
	w := func() bool { x = 2; return true } // @d2
	if x = get(); w() && x > 1 { // @uh
		use(x)
	}
}

// T: x d1>uh - ; d3>uh +
func if2GuardLiteralStored() {
	x := 1 // @d1
	if x = get(); if2Keep(func() int { return x }) { // @uh
		use(x)
	}
	x = 3 // @d3
	use(keptIf2())
}

// T: p.f d1>uh +
func if2FieldRebind() {
	p := mk()
	saved := p
	p.f = 1 // @d1
	p = mk()
	restore := func() bool { p = saved; return true }
	if p.f = 0; restore() && p.f > 0 { // @uh
		use(p.f)
	}
}

// T: p.f d1>uh +
func if2FieldRecursion(p *T, depth int) bool {
	if depth == 1 {
		p.f = 1 // @d1
		return true
	}
	if p.f = 0; if2FieldRecursion(p, depth+1) && p.f > 0 { // @uh
		use(p.f)
	}
	return true
}

// T: p.f d2>uh + ; p d1>uh -
func if2WholeInitFieldDef() {
	p := mk() // @d1
	q := p
	p.f = 2 // @d2
	if p = q; p.f > 0 { // @uh
		use(p.f)
	}
}

// T: x d2>uh +
func if2DerefDefAlias() {
	x := new(int) // @d1
	y := x
	*x = 2 // @d2
	if x = y; *x > 0 { // @uh
		use(x)
	}
}

// T: pkgIf2 d1>uh +
func if2PkgRecursion(depth int) bool {
	if depth == 1 {
		pkgIf2 = 1 // @d1
		return true
	}
	if pkgIf2 = 0; if2PkgRecursion(depth+1) && pkgIf2 > 0 { // @uh
		use(pkgIf2)
	}
	return true
}

// T: x d1>uh + ; d1>u1 - ; d2>u1 +
func if2ShadowRhsReadsOuter() {
	x := 1 // @d1
	if x := x + 1; x > 0 { // @d2 @uh
		use(x) // @u1
	}
}

// T: x d1>u1 - ; d2>u1 +
func if2SwitchCaseLine(k int) {
	x := 1 // @d1
	switch x = get(); k { // @d2
	case x: // @u1
		use(k)
	}
}

// ---- group K: the pair into the header line is dead, and the folded rule keeps it (refusals) ----

// T: x d1>uh -
func if2GuardLiteralCalled() {
	x := 1 // @d1
	if x = get(); func() bool { return x > 0 }() { // @uh
		use(x)
	}
}

// T: x d1>uh -
func if2HeaderInLiteral() {
	run(func() {
		x := 1 // @d1
		if x = get(); x > 0 { // @uh
			use(x)
		}
	})
}

// T: x d0>uh -
func if2NamedResultDeferRead() (x int) { // @d0
	if x = get(); x == 0 { defer func() { use(x) }() // @uh
		return 7
	}
	return
}

// T: x d1>uh -
func if2CapturedReadElsewhere() {
	x := 1 // @d1
	defer func() { use(x) }()
	if x = get(); x > 0 { // @uh
		use(x)
	}
}

// T: x d1>uh -
func if2AddressTakenElsewhere() {
	x := 1 // @d1
	p := &x
	use(p)
	if x = get(); x > 0 { // @uh
		use(x)
	}
}

// T: p d1>uh -
func if2StorageReadInGuard() {
	p := mk() // @d1
	if p = mk(); p.f > 0 { // @uh
		use(p)
	}
}

// T: x d1>uh -
func if2ParenTarget() {
	x := 1 // @d1
	if (x) = get(); x > 0 { // @uh
		use(x)
	}
}

// T: f d1>uh - ; ok d1>uh -
func if2FieldNameSpelling(t *T) {
	f, ok := 1, false // @d1
	if f, ok = t.f, true; ok && f > 0 { // @uh
		use(f)
	}
}

// T: s.f d1>uh -
func if2FieldPlain() {
	var s T
	s.f = 1 // @d1
	if s.f = get(); s.f > 0 { // @uh
		use(s.f)
	}
}

// T: pkgIf2 d1>uh -
func if2PkgVar() {
	pkgIf2 = 1 // @d1
	if pkgIf2 = get(); pkgIf2 > 0 { // @uh
		use(pkgIf2)
	}
}

// T: x d1>uh1 - ; d1>uh2 - ; d2>uh2 +
func if2SplitInitCond() {
	x := 1 // @d1
	if x = get(); // @d2 @uh1
	x > 0 { // @uh2
		use(x)
	}
}

// T: x d1>uh -
func if2SplitKeyword() {
	x := 1 // @d1
	if
	x = get(); x > 0 { // @uh
		use(x)
	}
}

// T: x d1>uh1 - ; d1>uh2 -
func if2SplitCondContinuation() {
	x := 1 // @d1
	if x = get(); x > 0 && // @uh1
		x < 10 { // @uh2
		use(x)
	}
}

// T: x d1>uh - ; d3>uh - ; d2>u1 +
func if2LabelOnHeader() {
	x := 1 // @d1
	n := 0
again:
	if x = get(); x > 0 { // @d2 @uh
		use(x) // @u1
	}
	if n < 2 {
		n++
		x = 3 // @d3
		goto again
	}
}

// T: x d1>uh - ; d2>u1 +
func if2SwitchTag() {
	x := 1 // @d1
	switch x = get(); x { // @d2 @uh
	case 1:
		use(x) // @u1
	}
}

// T: x d1>uh -
func if2TypeSwitchGuard() {
	var x interface{} = 1 // @d1
	switch x = if2Any(); v := x.(type) { // @uh
	case int:
		use(v)
	}
}

// ---- group F: `for` headers (deferred out of A2; pinned for the slice that takes them) ----

// T: c d0>uh - ; d2>uh + ; d1>u1 + ; d2>u1 +
func if2ForPostNextTest(n int) {
	c := 0 // @d0
	for c = 1; c < n; // @d1 @uh
	c = get() { // @d2
		use(c) // @u1
	}
}

// T: x d1>uh - ; d2>uh +
func if2ForWriterLiteral() {
	x := 1 // @d1
	w := func() { x = 2 } // @d2
	for x = get(); x < 2; { // @uh
		w()
	}
}

// ---- section 8 (A2 review round 2): inputs pinned after the fold ----

type if2N int

func (n *if2N) ptr() *if2N { return n }

// B4: `x.ptr()` passes `&x` implicitly, so the initializer reads d1's 7 through `*p` on the header
// row. A call or method value rooted at `x` keeps the pairs.
// T: x d1>uh +
func if2PtrRecvAddr() bool {
	x := if2N(7) // @d1
	p := x.ptr()
	if x = *p + 1; x == 8 { // @uh
		return true
	}
	return false
}

// Named results are refused: the bare `return` on the header row reads d1's 7 when `stop` holds,
// without running the `else if` initializer.
// T: x d1>uh +
func if2NamedResultBareReturn(stop bool) (x int) {
	x = 7 // @d1
	if stop { return } else if x = 0; x > 0 { // @uh
	}
	return
}

// Two raw def spans on one row coalesce into one edge into the header row (trace reconciliation:
// two raw drops, one materialized edge).
// T: x d0>uh - ; d1>uh - ; d2>u1 + ; d1>u1 +
func if2TwoToOne(n int) {
	x := 0 // @d0
	for i := 0; i < n; i++ {
		if x = get(); x > 0 { // @d2 @uh
			x = 1; x = 2 // @d1
		}
		use(x) // @u1
	}
}

// ---- PR review round 1: an address or a method value the refusals must not miss ----

type if2Box struct{ a [2]int }
type if2Emb struct{ if2N }
type if2NAlias = if2N

func if2MkT(v int) T            { return T{f: v} }
func if2TVal(t T) int           { return t.f }
func if2MkArr(v int) [2]int     { return [2]int{v, v} }
func if2ArrVal(a [2]int) int    { return a[0] }
func if2MkBox(v int) if2Box     { return if2Box{a: if2MkArr(v)} }
func if2BoxVal(b if2Box) int    { return b.a[0] }
func if2MkEmb(v if2N) if2Emb    { return if2Emb{v} }
func if2EmbVal(e if2Emb) if2N   { return e.if2N }

// B3: each function takes the address of the name behind a comment, then its header initializer
// reads d1's 7 through the pointer and writes 8 (the function returns true).
// T: x d1>uh +
func if2AddrComment() bool {
	x := 7 // @d1
	p := &(/* keep the address */ x)
	if x = *p + 1; x == 8 { // @uh
		return true
	}
	return false
}

// T: x d1>uh +
func if2AddrLineCommentNested() bool {
	x := 7 // @d1
	p := &( // keep the address
	(/* inner */ x))
	if x = *p + 1; x == 8 { // @uh
		return true
	}
	return false
}

// T: s d1>uh +
func if2AddrCommentField() bool {
	s := if2MkT(7) // @d1
	p := &(/* struct */ s).f
	if s = if2MkT(*p + 1); if2TVal(s) == 8 { // @uh
		return true
	}
	return false
}

// T: a d1>uh +
func if2AddrCommentElement() bool {
	a := if2MkArr(7) // @d1
	p := &(/* array */ a)[0]
	if a = if2MkArr(*p + 1); if2ArrVal(a) == 8 { // @uh
		return true
	}
	return false
}

// T: a d1>uh +
func if2SliceComment() bool {
	a := if2MkArr(7) // @d1
	q := (/* array */ a)[:]
	if a = if2MkArr(q[0] + 1); if2ArrVal(a) == 8 { // @uh
		return true
	}
	return false
}

// T: a d1>uh +
func if2SliceThreeIndexComment() bool {
	a := if2MkArr(7) // @d1
	q := (/* array */ a)[0:1:1]
	if a = if2MkArr(q[0] + 1); if2ArrVal(a) == 8 { // @uh
		return true
	}
	return false
}

// T: b d1>uh +
func if2SliceCommentField() bool {
	b := if2MkBox(7) // @d1
	q := (/* struct */ b).a[0:2]
	if b = if2MkBox(q[0] + 1); if2BoxVal(b) == 8 { // @uh
		return true
	}
	return false
}

// B4: a method value of a pointer receiver saves the address of the name; the method is declared
// in another file (`sibPtr`, helpers.go), promoted, reached through an alias, or imported.
// T: x d1>uh +
func if2MethodValueSibling() bool {
	x := if2N(7) // @d1
	g := x.sibPtr
	if x = *g() + 1; x == 8 { // @uh
		return true
	}
	return false
}

// T: x d1>uh +
func if2MethodValuePromoted() bool {
	x := if2MkEmb(7) // @d1
	g := x.sibPtr
	if x = if2MkEmb(*g() + 1); if2EmbVal(x) == 8 { // @uh
		return true
	}
	return false
}

// T: x d1>uh +
func if2MethodValueAlias() bool {
	x := if2NAlias(7) // @d1
	g := (/* alias */ x).sibPtr
	if x = *g() + 1; x == 8 { // @uh
		return true
	}
	return false
}

// T: x d1>uh +
func if2MethodValueImported() bool {
	x := if2MkBuf("7") // @d1
	g := x.String
	if x = if2MkBuf(g() + "8"); if2BufVal(x) == "78" { // @uh
		return true
	}
	return false
}

// A plain field read elsewhere is a selector the rule does not tell from a method value.
// T: s d1>uh -
func if2FieldReadElsewhere() bool {
	s := if2MkT(1) // @d1
	use(s.f)
	if s = if2MkT(8); if2TVal(s) == 8 { // @uh
		return true
	}
	return false
}

// ---- PR review round 2: an operand the grammar reads as a type still reads the name ----

type if2State struct {
	kind int
	next []func(int) *if2State
}

var if2Table = map[int]func(int) *if2State{7: func(v int) *if2State { return &if2State{kind: v} }}

func if2MkState(v int) *if2State {
	return &if2State{kind: v, next: []func(int) *if2State{func(d int) *if2State { return &if2State{kind: v + d} }}}
}
func if2Kind(s *if2State) int { return s.kind }

// The initializer picks the transition from the state d1 wrote (7), so the new state is 8.
// T: s d1>uh +
func if2CallElementOfField() bool {
	s := if2MkState(7) // @d1
	i := 0
	if s = s.next[i](1); if2Kind(s) == 8 { // @uh
		return true
	}
	return false
}

// The table has an entry for 7 only; any other key would call a nil function.
// T: s d1>uh +
func if2CallTableByField() bool {
	s := if2MkState(7) // @d1
	if s = if2Table[s.kind](8); if2Kind(s) == 8 { // @uh
		return true
	}
	return false
}
