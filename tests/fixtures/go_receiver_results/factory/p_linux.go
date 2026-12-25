package producer
import "example.test/tuple/q"

func SameProfile() (q.T, int) { return q.T{}, 0 }
func DifferentProfile() (q.T, int) { return q.T{}, 0 }
func MixedProfile() (q.T, error) { return q.T{}, nil }
