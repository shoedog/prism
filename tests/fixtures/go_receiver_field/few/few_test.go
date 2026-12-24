package few

type fake struct{}

func (fake) GetTested() string { return "" }
func (fake) PutTested()        {}

func (s *Svc) FromTest() { s.t.GetTested() }
