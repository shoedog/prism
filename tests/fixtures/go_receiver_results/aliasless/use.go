package aliasless
import "example.test/tuple/factory"
func by_clause() { _, y := producer.Pair(); y.Pick() } // RED
func by_clause_first() { x, _ := producer.Pair(); x.Pick() } // RED
