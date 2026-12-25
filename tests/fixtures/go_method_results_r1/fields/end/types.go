package end

type Base struct{}

func (Base) One() Good { return Good{} }

type Good struct{}

func (Good) Mark() {}

type Interface interface{ One() Good }
