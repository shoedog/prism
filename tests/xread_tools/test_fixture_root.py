"""The data root follows the repository layout or an explicit isolated override."""
from pathlib import Path

from fixture_root import fixture_root


def test_default_root_is_independent_of_cwd(monkeypatch, tmp_path):
    monkeypatch.delenv('XREAD_FIXTURE_ROOT', raising=False)
    monkeypatch.chdir(tmp_path)
    assert fixture_root() == Path(__file__).resolve().parents[1] / 'fixtures' / 'dfg_xread'


def test_override_does_not_fall_back_when_empty(monkeypatch, tmp_path):
    monkeypatch.setenv('XREAD_FIXTURE_ROOT', str(tmp_path))
    assert fixture_root() == tmp_path
    assert not (fixture_root() / 'policy.json').exists()
