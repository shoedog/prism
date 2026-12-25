package sealed

type Repo interface {
	GetSealed() string
	seal()
}

type In struct{}

func (In) GetSealed() string { return "" }
func (In) seal()             {}
