package setgap

type perOS interface {
	GetGap() string
	PutGap()
}

type here struct{}

func (here) GetGap() string { return "" }
func (here) PutGap()        {}

// PutGap of native is declared once per platform.
type native struct{}

func (*native) GetGap() string { return "" }

type waiter interface {
	WaitGap() <-chan struct{ n int }
	StopGap()
}

type clock struct{}

func (clock) WaitGap() <-chan struct{ n int } { return nil }
func (clock) StopGap()                 {}

type Svc struct {
	p perOS
	w waiter
}

func (s *Svc) PlatformImplementer() { s.p.GetGap() }
func (s *Svc) UnreadSignature()     { s.w.StopGap() }
