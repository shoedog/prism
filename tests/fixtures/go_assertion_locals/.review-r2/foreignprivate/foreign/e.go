package foreign
type E struct{}
func (E) m() { panic("foreign.E.m") }
