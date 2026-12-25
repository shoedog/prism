package lib

type Maker struct{}

func Start() Maker { return Maker{} }

type Ready struct{}

func (Maker) Build() Ready { return Ready{} }
func (Ready) Mark()        {}
