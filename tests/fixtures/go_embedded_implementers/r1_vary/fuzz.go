//go:build gofuzz

package vary

func (Base) Fuzz() {}

var _ Optional = Wrapper{}

func CallOptional(i Optional) { i.Do(); i.Fuzz() }
