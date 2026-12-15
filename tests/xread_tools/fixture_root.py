"""Resolve the data directory independently of the relocated tools and caller cwd."""
import os
from pathlib import Path


def fixture_root():
    override = os.environ.get('XREAD_FIXTURE_ROOT')
    return Path(override).resolve() if override else Path(__file__).resolve().parents[1] / 'fixtures' / 'dfg_xread'
