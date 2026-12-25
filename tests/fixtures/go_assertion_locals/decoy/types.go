package decoy

type Other struct{}

func (Other) Promoted() {}

type Collision struct{ Other }
