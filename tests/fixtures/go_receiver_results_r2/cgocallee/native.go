//go:build linux

package review
/* enum { enabled = 1 }; */
import "C"
func Use() string { _, x := F(); _ = C.enabled; return x.Mark() }
