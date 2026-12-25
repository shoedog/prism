//go:build !linux && !windows

package producer

import "example.test/tuple/q"

func SameProfile() (q.T, int) { return q.T{}, 0 }
