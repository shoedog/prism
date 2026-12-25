package dep

type Maker struct{}
type Good struct{}

func (Good) Mark()        {}
func (Maker) Build() Good { return Good{} }
