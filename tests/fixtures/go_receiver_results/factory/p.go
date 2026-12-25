package producer
import (
    "context"
    "example.test/tuple/q"
    "example.test/tuple/r"
)
type I interface { Work(); Marker() }
type Impl struct{}
func (Impl) Work() {}
func (Impl) Marker() {}
type Decoy struct{}
func (Decoy) Work() {}
func Pair() (q.T, r.T) { return q.T{}, r.T{} }
func Triple() (q.T, r.T, *q.T) { return q.T{}, r.T{}, nil }
func Quad() (a, b q.T, c r.T, d *q.T) { return }
func Comment() (a q.T, /* comment */ b r.T) { return }
func NamedOne() (d *q.T) { return }
func PlainOne() q.T { return q.T{} }
func Old() (q.T, error) { return q.T{}, nil }
func Alias() (int, q.Alias) { return 0, q.T{} }
func Defined() (q.D, int) { return 0, 0 }
func Interface() (I, context.Context) { return Impl{}, nil }
func NewI() (I, error) { return Impl{}, nil }
func OtherI() (Decoy, error) { return Decoy{}, nil }
func Generic[X any](x X) (X, int) { return x, 0 }
type Box[X any] struct{}
func (Box[X]) Get() {}
func GenericType() (Box[int], int) { return Box[int]{}, 0 }
type Maker struct{}
func (Maker) Pair() (q.T, r.T) { return Pair() }
type Left interface { Work() }
type Right interface { Work(); Marker() }
func Narrow() (Right, int) { return Impl{}, 0 }
func PairForReuse() (q.T, Impl) { return q.T{}, Impl{} }
func PairForAssignment() (Impl, error) { return Impl{}, nil }
