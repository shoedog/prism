package foreign

type Remote interface{ Cross() }
type Dotted struct{}

func (Dotted) Dot() {}

type Partial struct{}

func (Partial) Incomplete() {}

type OperandRemote interface{ ExternalOperandOnly() }
