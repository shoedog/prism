package matrix

func use(...interface{}) {}
func cond() bool        { return false }
func get() int          { return 0 }
func geterr() error     { return nil }

type T struct {
	f, g int
	a    *T
}

func (t *T) M()  {}
func (t T) V()   {}
func mk() *T     { return &T{} }
func sink(*T)    {}
func gen() []int { return nil }
