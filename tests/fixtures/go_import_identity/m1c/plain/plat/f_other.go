//go:build !linux && !windows

package plat

func F() [3]byte { return [3]byte{} }
