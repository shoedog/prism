package arrayrules

const ExternalSize = 8

type ExternalBase struct{}

func (ExternalBase) Width() (out [ExternalSize]byte) { return }

type ExternalWidth struct{ ExternalBase }

func (ExternalWidth) WidthTag() {}
