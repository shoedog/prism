//go:build linux

package tagged

type P struct{}

func (P) Platform() {}
func tagged(v any) {
	x, _ := v.(P)
	x.Platform() // case: tagged
	var written P
	written.Platform() // case: tagged_written
}
