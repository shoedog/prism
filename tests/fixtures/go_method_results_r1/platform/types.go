package platform

type Right struct{}

func (Right) Mark() {}

type Wrong struct{}

func (Wrong) Mark() {}

type LinuxBase struct{}

func (LinuxBase) One() Wrong { return Wrong{} }

type OtherBase struct{}

func (OtherBase) One() Right { return Right{} }

type Holder struct{ Member LinuxBase }

var Stable Holder

func use() {
	Global.One().Mark()
	Changed.One().Mark()
	Stable.Member.One().Mark()
}

var Ignored = OtherBase{}

func ignored() { Ignored.One().Mark() }
