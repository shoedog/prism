package outer

import "example.com/methodresults/collision/foreign"

type Builder interface{ Make() Wrong }
type Wrong struct{}

func (Wrong) Mark() {}

type Middle struct{ Builder }
type Outer struct {
	foreign.Builder
	Middle
}
