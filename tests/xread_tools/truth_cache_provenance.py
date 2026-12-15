"""Cache evidence only. The labeller still owns the decision and the recorded diagnostics."""
import os
from pathlib import Path
import re
import subprocess


class BoundRefusal(ValueError):
    """An oracle refusal reached through a bound argument or a completed AST check."""
    def __init__(self, message, files=()):
        super().__init__(message)
        self.files = files


class CacheAudit(list):
    def __init__(self, req):
        super().__init__()
        self.req = req
        self.bound_nonvariable = False
        self.confirmed = set()

    def check_inputs(self, argv, overlay=(), attempt=None):
        """Check actual entered headers while this particular clone still exists."""
        if self:
            return
        config = self.req['file']['config']
        row = self.req['coverage_row']
        if config['flags'] not in ([], ['-Wno-everything']):
            self.append('external compiler flags')
            return
        known = {*row['include_closure'], *config.get('artifacts', {}), row['label_tu']}
        root = Path(self.req['lane']['root'])
        args = [*argv[:-4], *overlay, '-E', '-H', '-Wsystem-headers', '-Werror=date-time', argv[-1]]
        try:
            pp = subprocess.run(args, cwd=root, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
            entered = {os.path.abspath(root / p)
                       for p in re.findall(r'^\.+ (.+?)(?: \(framework directory\))?$', pp.stderr, re.M)}
            if pp.returncode or entered - known:
                self.append('unbound preprocessing inputs')
            elif attempt and attempt['returncode'] == 1:
                # For unfamiliar wording ask clang for the diagnostic category.
                # Keep this auxiliary command and its output out of the receipt.
                paths = known | {str(root / self.req['file']['path'])}
                original = errors(attempt['diagnostics'], paths)
                if original and not all(SEMANTIC.match(message) for _,message in original):
                    args = [*argv[:-4], *overlay, '-fsyntax-only', '-fdiagnostics-show-category=name', argv[-1]]
                    tagged = subprocess.run(args, cwd=root, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
                    classified = errors(tagged.stderr, paths)
                    if tagged.returncode == 1 and classified and len(classified) == len(original):
                        if all(loc == oldloc and msg.startswith(oldmsg + ' [') and
                               msg[len(oldmsg):] in (' [Parse Issue]', ' [Semantic Issue]', ' [Declaration Issue]')
                               for (loc,msg), (oldloc,oldmsg) in zip(classified, original)):
                            self.confirmed.add(attempt['diagnostics'])
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            self.append('cache dependency check ' + type(error).__name__)


# A positive exit code alone also covers I/O errors and a driver reporting a dead cc1.
# Admit ordinary parser/type errors at bound source locations. Unknown errors retry.
SEMANTIC = re.compile(
    r"(?:use of undeclared identifier|expected |invalid operands? |incompatible |"
    r"call to undeclared function|unknown type name|redefinition of |"
    r"member reference |no member named |subscripted value |"
    r"initializer element is not |expression is not |"
    r"enumerator value |not an integer constant expression|"
    r"reference to |no matching |cannot (?:convert|initialize|assign|bind) |called object type |"
    r"indirection requires |invalid application of |variable has incomplete type)"
)
ERROR = re.compile(r"^(.+?)(:\d+:\d+): error: (.+)$")


def errors(diagnostics, paths):
    found = []
    for line in diagnostics.splitlines():
        if line == 'fatal error: too many errors emitted, stopping now [-ferror-limit=]':
            continue
        if 'error:' not in line or re.match(r'^\s*(?:\d+\s*)?\|', line):
            continue
        match = ERROR.match(line)
        if not match or match[1] not in paths:
            return []
        found.append((match[1]+match[2], match[3]))
    return found


def bound_failures(req, result, confirmed):
    attempts = [a for a in result.get('constant_attempts', ()) if a['returncode']]
    if result.get('returncode'):
        attempts.append(result)
    if not attempts:
        return True
    row = req['coverage_row'] or {}
    if req['file'].get('labeller_language') not in ('C', 'Cpp') or row.get('status') != 'clean':
        return False
    paths = {*row.get('include_closure', {}), row.get('label_tu'),
             str(Path(req['lane']['root']) / req['file']['path'])}
    for attempt in attempts:
        found = errors(attempt['diagnostics'], paths)
        if (attempt['returncode'] != 1 or not found or
                not (attempt['diagnostics'] in confirmed or all(SEMANTIC.match(msg) for _,msg in found))):
            return False
    return True
