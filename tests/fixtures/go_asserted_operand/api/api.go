package api

// Peer is the interface of the operands, Named the asserted one.
type Peer interface{ Close() error }

type Named interface{ Name() string }

type Wide interface{ Peer }

func New() Peer { return nil }
