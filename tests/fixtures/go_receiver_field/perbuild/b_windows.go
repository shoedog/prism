package perbuild

type perOS interface {
	GetOS() string
	Onlywindows()
}

type implwindows struct{}

func (implwindows) GetOS() string    { return "" }
func (implwindows) Onlywindows()     {}
func (implwindows) GetBuild() string { return "" }
func (implwindows) PutBuild()        {}

type host struct{}

func (host) GetHost() string { return "" }

type hwindows struct{}

func (hwindows) GetHost() string { return "" }
