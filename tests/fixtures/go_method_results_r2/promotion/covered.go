//go:build fast || alternate

package promotion

func covered(h Host) {
	v := h.Build()
	v.JoinMark()
}
