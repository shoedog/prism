package profiles

import "sync"

type Branch struct{ sync.Mutex }
