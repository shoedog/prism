// Package mybytes is imported under the alias `bytes` by app/cl_fakebytes.go.
package mybytes

type Buffer struct{}

func (b *Buffer) String() string { return "mybytes.Buffer.String" }
