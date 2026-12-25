package foreign

type ForeignReal struct{}

func (ForeignReal) Mark() {}

type Result struct{ ForeignReal }
type W = Result
