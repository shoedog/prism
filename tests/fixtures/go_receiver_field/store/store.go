package store

type Repo interface {
	GetStore() string
	PutStore()
}

type Mem struct{}

func (*Mem) GetStore() string { return "" }
func (*Mem) PutStore()        {}

type Half struct{}

func (Half) GetStore() string { return "" }
