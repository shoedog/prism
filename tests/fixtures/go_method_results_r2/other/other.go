package other

type Decoy struct{}

func (Decoy) Mark() {}

type W struct{ Decoy }
type Alias struct{ Decoy }
type FakeMaker struct{}

func (FakeMaker) Build() Decoy { return Decoy{} }

type FW struct{ FakeMaker }
