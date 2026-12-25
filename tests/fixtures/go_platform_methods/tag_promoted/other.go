//go:build !alpha

package tag_promoted

type Base struct{}
type Promoted struct{ Base }

func (Base) Ready()     {}
func (Promoted) Check() {}
