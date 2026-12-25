package tagalias

type Alias = Target
type Result struct{}

func (Result) AliasMark() {}

func acrossBuilds(x Alias) {
	v := x.Build()
	v.AliasMark()
}
