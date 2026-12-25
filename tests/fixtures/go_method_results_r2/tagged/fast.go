//go:build fast

package tagged

func (Result) Mark()          {}
func chainFast(m Maker)       { m.Build().Mark() }
func localFast(m Maker)       { x := m.Build(); x.Mark() }
func (Only) Build() Plain     { return Plain{} }
func (Split) Build() Plain    { return Plain{} }
func (Conflict) Build() Plain { return Plain{} }
func (Variant) Mark()         {}
func (Override) Build() Other { return Other{} }
func fastOnly(x Only)         { x.Build().Mark() }
func fastOverride(x Override) { x.Build().Mark() }
func fastVariant(x Maker)     { x.Variant().Mark() }
