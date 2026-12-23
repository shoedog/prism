package vis_test

import (
	"testing"

	"example.test/plain/vis"
)

func Pub() string { return "decoy: package vis_test is not importable" }

func TestTS01(t *testing.T) { _ = vis.HookForTest() }

func TestTS01b(t *testing.T) { _ = vis.Pub() }
