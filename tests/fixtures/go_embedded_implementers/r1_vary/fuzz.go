//go:build gofuzz

package vary

func (Base) Fuzz() {}

var _ Optional = Wrapper{}
