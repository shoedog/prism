package tag_promoted

type API interface {
	Run() string
	Ready()
}

type Good struct{}

func (Good) Run() string { return "good" }
func (Good) Ready()      {}

func ThroughParam(api API) { api.Run(); api.Ready() }

type ReadyAndCheck interface {
	Ready()
	Check()
}

func Control(api ReadyAndCheck) { api.Ready() }
