#!/usr/bin/env python3
"""Tests for scripts/ci/check_file_sizes.py, each on a small git repository."""

import os
import subprocess
import sys
import tempfile
import unittest

SCRIPT = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'check_file_sizes.py')
LIST = 'scripts/ci/file-size-ceilings.txt'

# No user or system configuration (signing, hooks), and a fixed identity.
ENV = dict(os.environ, GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM='1',
           GIT_AUTHOR_NAME='t', GIT_AUTHOR_EMAIL='t@example.invalid',
           GIT_COMMITTER_NAME='t', GIT_COMMITTER_EMAIL='t@example.invalid')


def code(n, name='x'):
    """`n` code lines: n weighted lines."""
    return ''.join(f'{name}{i} = {i}\n' for i in range(n))


class Repo(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.temp = temp.name
        self.root = os.path.join(self.temp, 'repo')
        os.mkdir(self.root)
        self.git('init', '-q', '-b', 'main')

    def git(self, *args, root=None):
        done = subprocess.run(['git', *args], cwd=root or self.root, env=ENV,
                              capture_output=True, text=True, check=True)
        return done.stdout.strip()

    def commit(self, files=None, ceilings=None):
        """Write `files` (None removes one) and the list, commit, return the commit."""
        files = dict(files or {})
        if ceilings is not None:
            files[LIST] = '# comment\n\n' + ''.join(f'{c} {p}\n' for p, c in ceilings.items())
        for path, text in files.items():
            full = os.path.join(self.root, path)
            if text is None:
                os.remove(full)
                continue
            os.makedirs(os.path.dirname(full), exist_ok=True)
            with open(full, 'w', encoding='utf-8') as handle:
                handle.write(text)
        self.git('add', '-A')
        self.git('commit', '-q', '--allow-empty', '-m', 'c')
        return self.git('rev-parse', 'HEAD')

    def pull_request(self, branch, onto='main'):
        """Check out what CI checks out for a pull request: `branch` merged into `onto`."""
        self.git('checkout', '-q', '--detach', onto)
        self.git('merge', '-q', '--no-ff', '-m', 'merge', branch)

    def branch(self, name, start='main'):
        self.git('checkout', '-q', '-b', name, start)

    def check(self, event='pull_request', before='', root=None):
        done = subprocess.run([sys.executable, SCRIPT, event, before], cwd=root or self.root,
                              env=ENV, capture_output=True, text=True)
        return done.returncode, done.stdout + done.stderr

    def passes(self, **kwargs):
        status, out = self.check(**kwargs)
        self.assertEqual(status, 0, out)
        return out

    def fails(self, *words, **kwargs):
        status, out = self.check(**kwargs)
        self.assertEqual(status, 1, out)
        for word in words:
            self.assertIn(word, out)
        return out

    def change(self, files=None, ceilings=None):
        """One pull request on the current main; leaves its merge result checked out."""
        self.branch('pr')
        self.commit(files, ceilings)
        self.pull_request('pr')


class CheckFileSizesTest(Repo):
    def test_unlisted_over_2000_fails(self):
        self.commit({'src/a.py': code(10)}, ceilings={})
        self.change({'src/a.py': code(2001)})
        self.fails('src/a.py', '2001', '2000', 'move-only')

    def test_exactly_2000_passes(self):
        self.commit(ceilings={})
        blank_and_comment = code(1999) + '\n' * 50 + '// half\n// half\n'
        self.change({'a.py': code(2000), 'b.rs': blank_and_comment})
        self.passes()
        self.commit({'b.rs': blank_and_comment + '// half\n'})
        out = self.fails('b.rs', '2000.5', event='push', before='HEAD^1')
        self.assertNotIn('a.py', out)

    def test_listed_above_ceiling_fails(self):
        self.commit({'big.py': code(2100)}, ceilings={'big.py': 2150})
        self.change({'big.py': code(2151)})
        self.fails('big.py', '2151', '2150', 'move-only')

    def test_listed_growth_below_ceiling_passes(self):
        self.commit({'big.py': code(2100)}, ceilings={'big.py': 2150})
        self.change({'big.py': code(2150)})
        self.passes()

    def test_first_list_accepts_only_files_over_2000_in_the_base(self):
        self.commit({'big.py': code(2100), 'small.py': code(100)})
        self.branch('good')
        self.commit(ceilings={'big.py': 2150})
        self.pull_request('good')
        self.passes()
        self.branch('bad')
        self.commit({'small.py': code(2100)}, ceilings={'big.py': 2150, 'small.py': 2150})
        self.pull_request('bad')
        out = self.fails('small.py', '2100', '2150')
        self.assertNotIn('big.py', out)
        self.branch('high', 'good~1')
        self.commit(ceilings={'big.py': 2151})
        self.pull_request('high', 'good~1')
        self.fails('big.py', '2151', 'rounded up')

    def test_links_are_not_files(self):
        self.commit({'big.py': code(2100), 'docs/long.py': code(2001)}, ceilings={'big.py': 2150})
        self.branch('pr')
        os.symlink('docs/long.py', os.path.join(self.root, 'alias.py'))
        self.commit()
        self.pull_request('pr')
        self.passes()
        os.remove(os.path.join(self.root, 'big.py'))
        os.symlink('alias.py', os.path.join(self.root, 'big.py'))
        self.commit()
        self.fails('big.py', 'remove', event='push', before='HEAD^1')
        os.rename(os.path.join(self.root, LIST), os.path.join(self.root, 'list.txt'))
        os.symlink('../../list.txt', os.path.join(self.root, LIST))
        self.commit()
        self.fails(LIST, 'regular file', event='push', before='HEAD^1')

    def test_new_entry_fails(self):
        self.commit({'other.py': code(100)}, ceilings={})
        self.change({'other.py': code(2100)}, ceilings={'other.py': 2150})
        self.fails('other.py', '2100', '2150', 'new entry', 'move-only')
        self.commit({'other.py': code(100)})
        self.fails('other.py', 'new entry', event='push', before='main')

    def test_raised_ceiling_fails(self):
        self.commit({'big.py': code(2100)}, ceilings={'big.py': 2150})
        self.change(ceilings={'big.py': 2160})
        self.fails('big.py', '2100', '2150', '2160', 'move-only')

    def test_lowered_ceiling_passes(self):
        self.commit({'big.py': code(2400), 'gone_small.py': code(2100)},
                    ceilings={'big.py': 2450, 'gone_small.py': 2150})
        self.change({'big.py': code(2100), 'gone_small.py': code(900)},
                    ceilings={'big.py': 2150})
        self.passes()

    def test_missing_file_fails(self):
        self.commit({'big.py': code(2100)}, ceilings={'big.py': 2150})
        self.change({'big.py': None})
        self.fails('big.py', '2150', 'remove')

    def test_vendor_and_fixtures_are_skipped(self):
        self.commit(ceilings={})
        big = code(2001)
        self.change({'vendor/v.js': big, 'docs/d.py': big, 'tests/fixtures/f.py': big,
                     'a/fixtures/b/f.rs': big, 'data.json': big, 'notes.md': big})
        self.passes()
        checked = ['src/docs/a.rs', 'src/vendor/b.py', 'fixtures.sh', 'c.js', 'd.mjs', 'd.cjs', 'e.ts']
        self.commit({path: big for path in checked})
        self.fails(*checked, event='push', before='HEAD^1')

    def test_push_compares_with_the_tip_before(self):
        before = self.commit({'big.py': code(2100)}, ceilings={'big.py': 2150})
        self.commit(ceilings={'big.py': 2200})
        self.commit({'unrelated.py': code(1)})
        # CI has a shallow clone: the tip before the push has to be fetched.
        clone = os.path.join(self.temp, 'clone')
        self.git('clone', '-q', '--depth=2', 'file://' + self.root, clone)
        self.fails('big.py', '2150', '2200', event='push', before=before, root=clone)

    def test_growth_then_shrink_fails_on_the_second_merge(self):
        self.two_pull_requests()
        for name in ('grow', 'shrink'):  # each is green alone
            self.pull_request(name)
            self.passes()
        self.git('checkout', '-q', 'main')
        before = self.git('rev-parse', 'main')
        self.git('merge', '-q', '--no-ff', '-m', 'first', 'grow')
        self.passes(event='push', before=before)
        before = self.git('rev-parse', 'main')
        self.git('merge', '-q', '--no-ff', '-m', 'second', 'shrink')
        self.fails('big.py', '2090', '2060', event='push', before=before)

    def test_shrink_then_growth_fails_on_the_pull_request(self):
        self.two_pull_requests()
        for name in ('grow', 'shrink'):  # each is green alone
            self.pull_request(name)
            self.passes()
        self.git('checkout', '-q', 'main')
        self.git('merge', '-q', '--no-ff', '-m', 'first', 'shrink')
        self.pull_request('grow')
        self.fails('big.py', '2090', '2060')

    def two_pull_requests(self):
        """`grow` adds 40 lines under the ceiling; `shrink` removes 150 and lowers it."""
        self.commit({'big.py': code(2200)}, ceilings={'big.py': 2250})
        self.branch('grow')
        self.commit({'big.py': code(2200) + code(40, 'grown')})
        self.branch('shrink')
        self.commit({'big.py': code(2200)[len(code(150)):]}, ceilings={'big.py': 2060})

    # Beyond the plan's list: what the check does when it cannot see a base.

    def test_push_whose_tip_before_cannot_be_fetched_is_an_error(self):
        self.commit(ceilings={})
        for before in ('1' * 40, ''):
            status, out = self.check(event='push', before=before)
            self.assertEqual(status, 2, out)
            self.assertIn('cannot be fetched', out)

    def test_push_of_a_new_branch_checks_sizes_only(self):
        self.commit({'big.py': code(2100)}, ceilings={'big.py': 2150})
        self.assertIn('sizes only', self.passes(event='push', before='0' * 40))
        self.commit({'big.py': code(2151)})
        self.fails('big.py', '2151', '2150', 'sizes only', event='push', before='0' * 40)

    def test_pull_request_that_is_not_a_merge_cannot_be_checked(self):
        self.commit(ceilings={})
        self.commit({'a.py': code(1)})
        status, out = self.check()
        self.assertEqual(status, 2, out)
        self.assertIn('HEAD^2', out)


if __name__ == '__main__':
    unittest.main()
