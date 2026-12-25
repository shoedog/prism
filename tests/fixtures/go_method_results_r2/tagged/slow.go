//go:build !fast

package tagged

func chainSlow(m Maker)       { m.Build().Mark() }
func localSlow(m Maker)       { x := m.Build(); x.Mark() }
func (Split) Build() Plain    { return Plain{} }
func (Conflict) Build() Other { return Other{} }
func (Variant) Mark()         {}
func slowOverride(x Override) { x.Build().Mark() }
func slowVariant(x Maker)     { x.Variant().Mark() }
