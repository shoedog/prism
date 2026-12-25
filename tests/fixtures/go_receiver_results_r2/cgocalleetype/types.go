//go:build cgo

package review

type A struct{}

func (A) Mark() string { return "A" }
