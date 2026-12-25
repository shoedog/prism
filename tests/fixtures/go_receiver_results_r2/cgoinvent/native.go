package review
/* enum { enabled = 1 }; */
import "C"
func F() (int, A) { return int(C.enabled), A{} }
