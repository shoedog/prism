package results

type TestOwner struct{}

func (TestOwner) Only() Result        { return Result{} }
func (TestOwner) Both() (bool, Other) { return false, Other{} }

func testUses(a TestOwner) {
	a.Only().Mark() // RED test-only-method
	_, x := a.Both()
	x.Mark() // RED test-multi
}
