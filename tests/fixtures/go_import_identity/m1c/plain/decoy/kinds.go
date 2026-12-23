// File stem kinds in another directory: decoys for the file-stem match.
package decoy

func Hook() string       { return "decoy" }
func Num(n int) int      { return n }
func Run() string        { return "decoy" }
func Map(xs []int) []int { return xs }
