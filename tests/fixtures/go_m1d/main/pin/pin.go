// Package pin: one of two packages with the same constructor and method names (rows WS).
package pin

type Client struct{}

func NewClient() *Client { return &Client{} }

func (c *Client) Send() string { return "pin.Client.Send" }
