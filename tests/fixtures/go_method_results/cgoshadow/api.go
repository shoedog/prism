package api

type Result interface{ Mark() string }
type Right struct{}
func (Right) Mark() int { return 1 }
type Factory struct{ Value Result }
func (f Factory) Make() Result { return f.Value }
