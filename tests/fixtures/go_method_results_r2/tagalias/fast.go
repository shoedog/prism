//go:build fast

package tagalias

type Target struct{}

func (Target) Build() Result { return Result{} }

func fastOnly(x Alias) {
	v := x.Build()
	v.AliasMark()
}
