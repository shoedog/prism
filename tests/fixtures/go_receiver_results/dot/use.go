package dot
import . "example.test/tuple/factory"
func by_dot() { _, y := Pair(); y.Pick() } // RED
