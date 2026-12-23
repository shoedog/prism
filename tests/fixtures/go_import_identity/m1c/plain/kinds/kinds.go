package kinds

func Map[T any](xs []T) []T { return xs }

var Hook = func() string { return "var" }

type Num int

func (n Num) Run() string { return "method" }
func Run() string         { return "func" }
