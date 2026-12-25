package probe

type error struct{}

func (error) Error() string { return "linux" }
func makeError() error      { return error{} }
