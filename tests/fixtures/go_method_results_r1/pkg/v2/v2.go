package pkg

type Good struct{}

func (Good) One() Right { return Right{} }

type Right struct{}

func (Right) Mark() {}

var F Good
