package p

type KV interface {
	Get(k string) (string, error)
}

type Ord struct{ KV }

func (o *Ord) Get(k string) (string, error) {
	r, err := o.KV.Get(k)
	if err != nil {
		return "", err
	}
	resp := r
	return resp, nil
}

type Plain struct{}

func (p *Plain) Get(k string) (string, error) {
	return k, nil
}

type Client struct{ KV }

func ViaInterface(c *Client) {
	x := "one"
	y, _ := c.Get(x)
	println(y)
}

func Direct(o *Ord) {
	a := "two"
	b, _ := o.Get(a)
	println(b)
}

func Other(o *Ord) {
	res, _ := o.Get("lit")
	println(res)
}
