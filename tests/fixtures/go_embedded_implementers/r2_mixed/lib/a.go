package lib

type Base struct{}

func (Base) Name() string { return "" }

type W struct{ Base }
