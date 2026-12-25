package dep

type Maker struct{}
type Vendored struct{}

func (Vendored) Mark()        {}
func (Maker) Build() Vendored { return Vendored{} }
