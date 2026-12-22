package app

import (
	"os"
	"testing"

	"example.com/m1d/lib"
)

// The compiler and the run decide the callee: every method returns its own name.
func TestRows(t *testing.T) {
	svc := &Svc{t: &lib.T{}, n: &node{}, d: lib.A{}, in: inner{t: &lib.T{}}, hook: func(string) string { return "hook" }}
	oth := &Other{t: &lib.U{}, n: &node2{}}
	ch := func() <-chan *Other { c := make(chan *Other, 1); c <- oth; return c }
	ps := &PS{PT: &PT{}}
	h := &holder{pt: &PT{}, e: &PE{}}
	fm := &fmHolder{fm: &FM{M: func(string) string { return "field FM.M" }}}
	ie := &ieHolder{ie: &IE{Doer: lib.A{}}}
	deep := &Deep{l1: l1{l2: l2{t3: &lib.T{}}}, items: []*lib.T{{}}, byKey: map[string]*lib.T{"k": {}}}
	s4 := &Svc4{base: base{t: &lib.T{}}}
	sub := (*Sub)(svc)
	box := &Box[*lib.U]{v: &lib.U{}, t: &lib.T{}}
	rows := []struct{ row, got, want string }{
		{"RB01", svc.RB01(), "lib.T.M"},
		{"RB02", svc.RB02(), "lib.T.String"},
		{"RB03", svc.RB03(), "app.node.add"},
		{"RB04", svc.RB04(), "lib.T.M"},
		{"RB05", svc.RB05(), "lib.A.Do"},
		{"RB06", svc.RB06(), "hook"},
		{"RB07", (*svc).RB07(), "lib.T.M"},
		{"RB10", svc.RB10(ch()), "lib.T.M|lib.U.M|lib.T.M"},
		{"RB11", svc.RB11(oth), "lib.T.M|lib.U.M|lib.T.M"},
		{"RB12", svc.RB12([]*Other{oth}), "lib.U.M|lib.T.M"},
		{"RB13a", svc.RB13(oth), "lib.U.M|lib.T.M"},
		{"RB13b", svc.RB13(svc), "lib.T.M|lib.T.M"},
		{"RB14", svc.RB14(), "lib.T.M|lib.U.M"},
		{"RB15", svc.RB15(oth), "lib.U.M"},
		{"RB16", svc.RB16(oth), "lib.U.M"},
		{"RB17", svc.RB17(oth), "lib.U.M|lib.U.M|lib.T.M"},
		{"RB18", svc.RB18(), "lib.U.M|lib.T.M"},
		{"RB19", svc.RB19(), "lib.T.M"},
		{"RB20", svc.RB20(svc), "lib.T.M"},
		{"RB21", svc.RB21(), "lib.T.M"},
		{"RB22", sub.RB22(), "lib.T.M"},
		{"RB23", box.RB23(), "lib.T.M"},
		{"RB24", box.RB24(), "lib.U.M"},
		{"RB25", deep.RB25(), "lib.T.M"},
		{"RB26", deep.RB26(), "lib.T.M"},
		{"RB27", deep.RB27(), "lib.T.M"},
		{"RB28", svc.RB28(), "lib.T.M"},
		{"RB29", svc.RB29(), "lib.T.M"},
		{"RB30", deep.RB30(), "lib.T.M"},
		{"RB31", newSvc3().RB31(), "p1.kit.Client.Name|p2.kit.Client.Name"},
		{"RB32", s4.RB32(), "lib.T.M"},
		{"RB33", s4.RB33(), "lib.T.M"},
		{"RB34", svc.RB34(), "lib.U.M"},
		{"RB35", sub.RB35(), "lib.U.M"},
		{"RB36", s4.RB36(), "lib.U.M"},
		{"PB01", PB01(svc, oth), "lib.U.M"},
		{"PB02", PB02(svc, ch()), "lib.U.M"},
		{"PB03", PB03(svc, oth), "lib.U.M"},
		{"PB04", PB04(svc, []*Other{oth}), "lib.U.M"},
		{"PB05", PB05(svc, oth), "lib.U.M"},
		{"PB06", PB06(svc), "lib.U.M"},
		{"PB07", PB07(svc, oth), "app.Other.Do"},
		{"PB08", PB08(svc, ch()), "app.Other.Do"},
		{"PB09", PB09(svc, oth), "app.Other.Do"},
		{"PB10", PB10(svc), "lib.T.M|app.Svc.Do"},
		{"PB11", PB11(), "app.dcCL.add"},
		{"PB12", PB12(), "app.dcCL.add"},
		{"PB13", PB13(), "lib.T.M"},
		{"SR01", svc.SR01(), "app.Svc.Do"},
		{"SR02", svc.SR02(ch()), "app.Other.Do"},
		{"SR03", svc.SR03(oth), "app.Other.Do"},
		{"SR04", svc.SR04(lib.A{}), "lib.A.Do"},
		{"SR05", svc.SR05(), "app.Other.Do"},
		{"SR06", svc.SR06([]*Other{oth}), "app.Other.Do"},
		{"SR07", svc.SR07(), "app.Other.Do"},
		{"SR08", SR08(), "app.Other.Do"},
		{"SR09", svc.SR09(), "lib.A.Do"},
		{"SR10", svc.SR10(), "app.Svc.Do"},
		{"PR01", ps.PR01(), "q.Q.M"},
		{"PR02", PR02(ps), "q.Q.M"},
		{"PR03", ps.PR03(), "q.Q.M"},
		{"PR04", PR04(ps), "q.Q.M"},
		{"PR05", PR05(ps.PT), "q.Q.M"},
		{"PR06", h.PR06(), "q.Q.M"},
		{"PR07", h.PR07(), "app.PU.M"},
		{"PR08", PR08(h), "q.Q.M"},
		{"PR09", PR09(h), "app.PU.M"},
		{"PR10", fm.PR10(), "field FM.M"},
		{"PR11", PR11(fm), "field FM.M"},
		{"PR12", ie.PR12(), "lib.A.Do"},
		{"PR13", PR13(ie), "lib.A.Do"},
		{"PR14", PR14(&PT2{Mer: numM(0)}), "app.numM.M"},
		{"PR15", PR15(&PT3{}), "app.numM.M"},
		{"PR16", PR16(&PT4{}), "q.Q.M"},
		{"PR17", PR17(&PT5{}), "app.PU.M"},
		{"SD01", (&stdSvc{}).SD01(), "locked"},
		{"WS01", WS01(true, true), "pin.Client.Send|bet.Client.Send"},
		{"WS02a", WS02(1), "lib.T.M"},
		{"WS02b", WS02(2), "lib.U.M"},
		{"WS03", WS03(), "lib.T.M"},
		{"CL01", CL01(), "lib.T.M"},
		{"CL02", CL02(), "app.node.add"},
		{"CL03", CL03(), "lib.T.M"},
		{"CL04", CL04(), "app.node.add"},
		{"CL05", CL05(), "lib.T.M"},
		{"CL06", CL06(), "lib.T.M"},
		{"CL07", CL07(), "lib.T.String"},
		{"CL08", CL08(), "lib.T.M"},
		{"CL09", CL09(), "lib.T.M|lib.U.M"},
		{"CL10", CL10(), "lib.T.M|lib.U.M"},
		{"CL11", CL11(), "lib.T.M"},
		{"CL12", CL12(), "lib.T.M"},
		{"CL13", CL13(), "lib.T.String"},
		{"CL14", CL14(), "lib.T.M"},
		{"CL17", CL17(), "app.node.add"},
		{"CL18", CL18(), "app.node.add"},
		{"CL19", CL19(), "app.node.add"},
		{"CL25", CL25(), "app.litV.Tag"},
		{"CL15", CL15(), "lib.T.M"},
		{"CL16a", CL16(true), "lib.U.M"},
		{"CL16b", CL16(false), "lib.T.M"},
		{"CL20", CL20(), "lib.U.M|app.wrapT.M"},
		{"CL21", CL21(), "lib.U.M|app.wrapT.M"},
		{"CL22", CL22(), "lib.U.M|app.wrapT.M"},
		{"CL23", CL23(), "lib.U.M|app.wrapT.M"},
		{"CL24", CL24(&lib.U{}), "lib.U.M|app.wrapT.M"},
		{"CL30", CL30(), "lib.U.M"},
		{"CL31", CL31(func(*lib.T) *lib.U { return &lib.U{} }), "lib.U.M"},
		{"CL40", CL40(), "lib.T.M"},
		{"CL41", CL41(), "lib.U.M"},
		{"CL42", CL42(), "lib.T.M"},
		{"CL43", CL43(), "lib.U.M"},
		{"CL50", CL50(), "ver.Ctx.Log"},
		{"CL51", CL51(), "realname.R.M"},
		{"CL52", CL52(), "realname.R.M"},
		{"CL60", CL60(), ""},
		{"CL61", CL61(), ""},
		{"CL62", CL62(), ""},
		{"CL63", CL63(), "mybytes.Buffer.String"},
		{"CL64", CL64(), "lib.U.String"},
		{"CV01", CV01(1), "conv.Num.String"},
		{"CV02", CV02(1), "conv.Num.String"},
		{"CV05", CV05(), "conv.Num.String"},
		{"CV06", CV06(1), "app.dcCV.Num"},
		{"CV08", CV08(65), "app.myNum.StringA"},
		{"TV01", svc.tv01(), "app.node.testOnly"},
	}
	for _, r := range rows {
		if r.got != r.want {
			t.Errorf("%s: got %q, want %q", r.row, r.got, r.want)
		}
	}
	if CV03(1) != 2 || CV04(1) != 3 {
		t.Errorf("CV03/CV04: got %d, %d", CV03(1), CV04(1))
	}
}

// TestNaiveProbe is the negative probe: it asserts the answer a reader gets by SPELLING (the receiver's
// declared field, the deeper promoted method, the method named like the callee, the type named like
// the local). Every line must fail; `M1D_PROBE=1 go test -run TestNaiveProbe` must exit non-zero with
// one error per row. Without the variable the test is skipped.
func TestNaiveProbe(t *testing.T) {
	if os.Getenv("M1D_PROBE") == "" {
		t.Skip("set M1D_PROBE=1")
	}
	svc := &Svc{t: &lib.T{}}
	oth := &Other{t: &lib.U{}}
	ch := make(chan *Other, 2)
	ch <- oth
	ch <- oth
	rows := []struct{ row, got, naive string }{
		{"RB10", svc.RB10(ch), "lib.T.M|lib.T.M|lib.T.M"},
		{"RB11", svc.RB11(oth), "lib.T.M|lib.T.M|lib.T.M"},
		{"SR02", svc.SR02(ch), "app.Svc.Do"},
		{"SR07", svc.SR07(), "app.Svc.Do"},
		{"PB02", PB02(svc, func() <-chan *Other { c := make(chan *Other, 1); c <- oth; return c }()), "lib.T.M"},
		{"PR01", (&PS{PT: &PT{}}).PR01(), "app.PU.M"},
		{"PR15", PR15(&PT3{}), "app.PU.M"},
		{"CL20", CL20(), "app.wrapT.M|app.wrapT.M"},
		{"CL21", CL21(), "app.wrapT.M|app.wrapT.M"},
		{"CL41", CL41(), "app.wrapT.M"},
		{"CL43", CL43(), "lib.T.M"},
		{"CL64", CL64(), ""},
		{"CV06", CV06(1), "conv.Num.String"},
	}
	for _, r := range rows {
		if r.got != r.naive {
			t.Errorf("%s: go calls %q, the spelling reading says %q", r.row, r.got, r.naive)
		}
	}
}
