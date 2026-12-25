package results

type Platform struct{}

func platform(a Platform) {
	a.Equal().Mark()        // RED platform-equal
	a.Different().Mark()    // STAY platform-different
	a.CgoEqual().Mark()     // RED cgo-equal
	a.CgoDifferent().Mark() // STAY cgo-different
}
