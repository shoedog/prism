package decoy
type Other struct{}
func (Other) M(){ panic("Other.M") }
type Alias struct{ Other }
