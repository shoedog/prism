//go:build !linux

package results

func (Platform) Equal() Result    { return Result{} }
func (Platform) Different() Other { return Other{} }
