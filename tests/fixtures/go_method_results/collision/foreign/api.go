package foreign

type Builder interface{ Make() Right }
type Right struct{}

func (Right) Mark() {}
