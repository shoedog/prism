package main

import io "io"

type Need interface{ N() }
type Want interface{ M() string }
type A struct{}

func (A) N()           {}
func (A) M() string    { return "A" }
func (A) Close() error { return nil }

type B struct{}

func (B) M() string { return "B" }

var v Need = A{}
var unread io.Closer = A{}
var x, _ = v.(Want)
var y, _ = unread.(Want)

func global() string        { return x.M() }
func unknownGlobal() string { return y.M() }
func local() string         { x, _ := v.(Want); return x.M() }
func unknownLocal() string  { y, _ := unread.(Want); return y.M() }
func main()                 { println(global(), unknownGlobal(), local(), unknownLocal()) }

type BuildResult interface{ Tail() }
type Builder interface{ Build() BuildResult }

type AResult struct{}
type BResult struct{}

func (AResult) Tail() {}
func (BResult) Tail() {}

func (A) Build() BuildResult { return AResult{} }
func (B) Build() BuildResult { return BResult{} }

var built, _ = v.(Builder)

func globalChain() { built.Build().Tail() }

var (
	groupExplicit     Want = A{}
	groupAssertion, _      = v.(Want)
	groupConcrete, _       = any(A{}).(A)
)

func explicitGroup() { groupExplicit.M() }
func assertedGroup() { groupAssertion.M() }
func concreteGroup() { groupConcrete.M() }
