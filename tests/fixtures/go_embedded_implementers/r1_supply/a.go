package supply

type Token struct{}
type Public interface {
	Do()
	Name(Token)
}

func CallPublic(i Public) { i.Do() }

type Private interface {
	Do()
	seal()
}

func CallPrivate(i Private) { i.Do() }

type PrivateOrigin interface{ seal() }
type PublicOrigin interface{ Name(Token) }
type GoodPrivate struct{ PrivateOrigin }

func (GoodPrivate) Do() {}

type GoodPublic struct{ PublicOrigin }

func (GoodPublic) Do() {}

var _ Private = GoodPrivate{}
var _ Public = GoodPublic{}
