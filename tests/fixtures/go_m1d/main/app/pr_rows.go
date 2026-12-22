package app

// PR rows: promotion and field/method competition behind a field hop (review finding 2).

// dcPR: same-file decoy.
type dcPR struct{}

func (dcPR) M(s string) string  { return "app.dcPR.M" }
func (dcPR) Do(s string) string { return "app.dcPR.Do" }

// PR01, PR02: the last hop is the embedded field PT; PT.M is q.Q.M (depth 1), PU.M is deeper.
func (s *PS) PR01() string { return s.PT.M("a") }
func PR02(s *PS) string    { return s.PT.M("a") }

// PR03 to PR05: no field hop; the same promotion through a self call and typed parameters.
func (s *PS) PR03() string { return s.M("a") }
func PR04(s *PS) string    { return s.M("a") }
func PR05(t *PT) string    { return t.M("a") }

// PR06, PR08: a NAMED field of type *PT.
func (h *holder) PR06() string { return h.pt.M("a") }
func PR08(h *holder) string    { return h.pt.M("a") }

// PR07, PR09: a named field of type *PE; PE.M is PU.M through a local embed only.
func (h *holder) PR07() string { return h.e.M("a") }
func PR09(h *holder) string    { return h.e.M("a") }

// PR10, PR11: FM has a FIELD M (a function value) at depth 0; the promoted method PU.M is hidden.
func (h *fmHolder) PR10() string { return h.fm.M("a") }
func PR11(h *fmHolder) string    { return h.fm.M("a") }

// PR12, PR13: the method comes from an embedded interface.
func (h *ieHolder) PR12() string { return h.ie.Do("a") }
func PR13(h *ieHolder) string    { return h.ie.Do("a") }

// PR14 to PR16: a shallower supplier the legacy promotion walk does not follow.
func PR14(t *PT2) string { return t.M("a") }
func PR15(t *PT3) string { return t.M("a") }
func PR16(t *PT4) string { return t.M("a") }

// PR17: the cross-package embed has no M; PU.M is right, but it is deeper than an embed prism cannot read.
func PR17(t *PT5) string { return t.M("a") }
