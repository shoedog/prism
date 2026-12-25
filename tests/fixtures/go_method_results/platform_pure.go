//go:build !cgo

package results

func (Platform) CgoEqual() Result     { return Result{} }
func (Platform) CgoDifferent() Result { return Result{} }
