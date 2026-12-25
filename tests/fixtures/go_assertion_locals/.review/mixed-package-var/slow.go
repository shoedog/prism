//go:build !fast

package p

var x, _ = any(T{}).(T)
