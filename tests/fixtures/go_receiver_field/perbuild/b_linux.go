package perbuild

type perOS interface {
	GetOS() string
	Onlylinux()
}

type impllinux struct{}

func (impllinux) GetOS() string    { return "" }
func (impllinux) Onlylinux()       {}
func (impllinux) GetBuild() string { return "" }
func (impllinux) PutBuild()        {}

type host interface{ GetHost() string }

type hlinux struct{}

func (hlinux) GetHost() string { return "" }
