//go:build !linux

// Elsewhere T is a FUNCTION: platc.T(n) is a call.
package platc

func T(n int) int { return n + 100 }
