//go:build fast

package main

func (Outer) M() string { return "fast" }
