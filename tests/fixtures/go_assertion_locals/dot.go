package assertions

import . "example.org/assertions/foreign"

func dot(v any) {
	x, _ := v.(Dotted)
	x.Dot() // case: dot
	var w Dotted
	w.Dot() // case: dot_written
}
