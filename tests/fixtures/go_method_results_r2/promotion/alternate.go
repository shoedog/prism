//go:build !fast && alternate

package promotion

type Builder interface{ Build() Result }
