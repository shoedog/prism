package probe

type A []int

func (A) Mark() {}

type B struct{}

func (B) Mark()    {}
func Conversion()  { var x = F(0); x.Mark() }
func Predeclared() { a := A{}; var x = append(a, 1); x.Mark() }
