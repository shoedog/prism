package promotion

type Host struct{ Builder }

type Result struct{}

func (Result) JoinMark() {}

func gap(h Host) {
	v := h.Build()
	v.JoinMark()
}
