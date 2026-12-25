package q
type T struct{}
func (T) Pick() {}
type Alias = T
type D int
func (D) Defined() {}
