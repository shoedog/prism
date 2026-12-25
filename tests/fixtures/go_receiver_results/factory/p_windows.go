package producer
import "example.test/tuple/q"
import "example.test/tuple/r"
func SameProfile() (q.T, int) { return q.T{}, 0 }
func DifferentProfile() (r.T, int) { return r.T{}, 0 }
func MixedProfile() (r.T, int) { return r.T{}, 0 }
