package foreign
type Need interface{ eval() }
type Token struct{}
func (Token) eval() {}
