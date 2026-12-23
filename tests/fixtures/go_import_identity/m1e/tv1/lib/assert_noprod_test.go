//go:build !production

package lib_test

import "example.test/tv1/lib"

var _ [2]byte = lib.F()
