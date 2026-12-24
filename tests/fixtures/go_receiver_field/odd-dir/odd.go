package oddname

type Repo interface {
	GetOdd() string
	PutOdd()
}

type Mem struct{}

func (Mem) GetOdd() string { return "" }
func (Mem) PutOdd()        {}
