//go:build !cgo

package api

func typedControl(a Result) {
	a.Mark()
}
