package probe

type B struct{}

func (B) Error() string { return "windows" }
func makeError() error  { return B{} }
