package foreign

type Token struct{}
type PrivateOrigin interface{ seal() }
type PublicOrigin interface{ Name(Token) }
type BadPrivate struct{ PrivateOrigin }

func (BadPrivate) Do() {}

type BadPublic struct{ PublicOrigin }

func (BadPublic) Do() {}
