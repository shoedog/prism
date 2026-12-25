package app
import (
    "context"
    p "example.test/tuple/factory"
    "example.test/tuple/q"
    "example.test/tuple/r"
)
func Own() (q.T, r.T) { return q.T{}, r.T{} }
func pair_first() { x, _ := p.Pair(); x.Pick() } // RED
func pair_second() { _, y := p.Pair(); y.Pick() } // RED
func triple_first() { x, _, _ := p.Triple(); x.Pick() } // RED
func triple_second() { _, y, _ := p.Triple(); y.Pick() } // RED
func triple_third() { _, _, z := p.Triple(); z.Pick() } // RED
func grouped_second() { _, y, _, _ := p.Quad(); y.Pick() } // RED
func named_fourth() { _, _, _, z := p.Quad(); z.Pick() } // RED
func comments() { _, y := p.Comment(); y.Pick() } // RED
func one_named() { d := p.NamedOne(); d.Pick() } // RED
func one_plain() { d := p.PlainOne(); d.Pick() } // STAY
func old_pair() { x, _ := p.Old(); x.Pick() } // STAY
func same_package() { _, y := Own(); y.Pick() } // RED
func local_var() { var _, y = p.Pair(); y.Pick() } // RED
func later_assignment() { var x q.T; x, _ = p.Pair(); x.Pick() } // STAY
func branch_assignment(b bool) {
    var x p.Left = p.Decoy{}
    if b { x, _ = p.Narrow() }
    x.Work() // STAY
}
func old_name() { err, x := p.NewI(); _ = x; y, err := p.PairForReuse(); _ = y; err.Work() } // STAY
func new_name() { err, x := p.NewI(); _ = x; y, err := p.PairForReuse(); _ = err; y.Pick() } // RED
func shadow() { x, _ := p.Pair(); _ = x; { _, x := p.Pair(); x.Pick() } } // RED
func closure() func() { _, x := p.Pair(); return func() { x.Pick() } } // RED
func result_alias() { _, x := p.Alias(); x.Pick() } // RED
func result_defined() { x, _ := p.Defined(); x.Defined() } // RED
func result_interface() { x, _ := p.Interface(); x.Work() } // RED
func result_stdlib() { _, x := p.Interface(); x.Done() } // STAY
func same_profile() { x, _ := p.SameProfile(); x.Pick() } // RED
func different_profile() { x, _ := p.DifferentProfile(); x.Pick() } // STAY
func generic_fn() { x, _ := p.Generic(q.T{}); x.Pick() } // STAY
func generic_type() { x, _ := p.GenericType(); x.Get() } // STAY
func method_result(m p.Maker) { _, x := m.Pair(); x.Pick() } // RED: go/types gives x type r.T from slot two.
func variable_call() { f := p.Pair; _, x := f(); x.Pick() } // STAY
func several_rhs() { x, y := q.T{}, r.T{}; _ = y; x.Pick() } // STAY
func local_var_rhs() { x := p.PlainOne(); x, _ = p.Pair(); x.Pick() } // STAY
func later_different_type() { x, _ := p.NewI(); x, _ = p.PairForAssignment(); x.Work() } // STAY
var _, packageResult = p.Pair()
func package_var() { packageResult.Pick() } // STAY
var _ context.Context
func mixed_profile() { x, _ := p.MixedProfile(); x.Pick() } // STAY
