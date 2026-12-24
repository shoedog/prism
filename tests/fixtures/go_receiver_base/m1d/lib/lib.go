// Package lib: the types the rows call into. Every method returns its own name, so `go test` states the callee.
package lib

type T struct{ Name string }

func (t *T) M(s string) string { return "lib.T.M" }
func (t T) String() string     { return "lib.T.String" }
func (t *T) Child() *T         { return t }

type U struct{ Name string }

func (u *U) M(s string) string { return "lib.U.M" }
func (u U) String() string     { return "lib.U.String" }

type Doer interface{ Do(s string) string }

type A struct{}

func (A) Do(s string) string { return "lib.A.Do" }

type B struct{}

func (*B) Do(s string) string { return "lib.B.Do" }
