//go:build linux || windows

package clzuse

import x "example.test/plain/clz"

func BN06() int { return len(x.F()) }
