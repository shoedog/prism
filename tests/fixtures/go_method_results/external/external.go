package external

type Foreign interface{ ForeignOne() ForeignResult }
type ForeignResult struct{}

func (ForeignResult) ForeignMark() {}
