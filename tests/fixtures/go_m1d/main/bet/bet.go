// Package bet: the other one.
package bet

type Client struct{}

func NewClient() *Client { return &Client{} }

func (c *Client) Send() string { return "bet.Client.Send" }
