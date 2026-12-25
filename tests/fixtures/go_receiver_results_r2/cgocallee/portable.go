//go:build !linux || !cgo

package review
func Use() string { return "portable" }
