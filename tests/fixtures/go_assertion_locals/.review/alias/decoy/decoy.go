package decoy

type Other struct{}

func (Other) M() string { return "decoy" }

type Collision struct{ Other }
