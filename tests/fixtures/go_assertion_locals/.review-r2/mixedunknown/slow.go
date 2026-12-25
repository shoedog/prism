//go:build !fast
package main
import "bytes"
var x, _ = any(&bytes.Buffer{}).(*bytes.Buffer)
