//! `x.remove(..)` in Python is a file removal only when `x` is a file system (#1158): `os`
//! under any import name or bound to the receiver, a receiver whose name says file system, or any
//! receiver in a file that imports one. Lists, sets and other unknown receivers say nothing. Every `# SINK` line is classified, in source order.

use super::*;

fn answers(source: &str) -> Vec<Option<&'static str>> {
    let parsed = ParsedFile::parse("t", source, Language::Python).unwrap();
    source
        .lines()
        .enumerate()
        .filter(|(_, l)| l.contains("# SINK"))
        .map(|(i, l)| {
            let name = if l.contains("drop(") {
                "drop"
            } else {
                "remove"
            };
            let ids = parsed.identifiers_on_line(i + 1);
            let id = ids.iter().find(|n| parsed.node_text(n) == name).unwrap();
            SinkClassifier::default()
                .classify("t", &parsed, *id, name, &[])
                .map(|h| h.rule())
        })
        .collect()
}

const FILE: Option<&str> = Some("py-file-remove");

/// Each source holds one `# SINK` line and is expected to answer `want`.
fn each(want: Option<&str>, sources: &[&str]) {
    for s in sources {
        assert_eq!(answers(s), [want], "{s}");
    }
}

#[test]
fn os_under_any_import_name_is_a_file_removal() {
    each(
        FILE,
        &[
            "import os\nos.remove(x)  # SINK\n",
            "import os.path\nos.remove(x)  # SINK\n",
            "import os as o\ndef f(x):\n    o.remove(x)  # SINK\n",
            "def f(x):\n    os.remove(x)  # SINK\n",
            "def f(x):\n    import os as _o\n    _o.remove(x)  # SINK\n",
            "import aiofiles.os\nasync def f(x):\n    await aiofiles.os.remove(x)  # SINK\n",
            "import aiofiles.os as aio\nasync def f(x):\n    await aio.remove(x)  # SINK\n",
            "from aiofiles import os as aio\nasync def f(x):\n    await aio.remove(x)  # SINK\n",
        ],
    );
}

#[test]
fn a_bare_remove_that_comes_from_os_is_a_file_removal() {
    each(
        FILE,
        &[
            "from os import remove\nremove(x)  # SINK\n",
            "from os import remove as drop\ndrop(x)  # SINK\n",
            "from os import *\ndef f(x):\n    remove(x)  # SINK\n",
            "import os\nremove = os.remove\ndef f(x):\n    remove(x)  # SINK\n",
            "from smbclient import remove\nremove(x)  # SINK\n",
            "def f(x, remove=os.remove):\n    remove(x)  # SINK\n",
            "def f(x, d):\n    remove = shutil.rmtree if d else os.remove\n    remove(x)  # SINK\n",
            "def f(x, d):\n    if d:\n        remove = print\n    else:\n        remove = os.unlink\n    remove(x)  # SINK\n",
            "from shutil import rmtree\nremove = rmtree\ndef f(x):\n    remove(x)  # SINK\n",
            "def f(x):\n    for remove in (os.remove, os.rmdir):\n        remove(x)  # SINK\n",
            "def f(self, x):\n    remove = self._fs.remove\n    remove(x)  # SINK\n",
        ],
    );
}

#[test]
fn a_receiver_named_like_a_file_system_is_a_file_removal() {
    each(
        FILE,
        &[
            "def f(fs, x):\n    fs.remove(x)  # SINK\n",
            "def f(self, x):\n    self.fs.remove(x)  # SINK\n",
            "def f(self, x):\n    self._fs.remove(x)  # SINK\n",
            "def f(sftp, x):\n    sftp.remove(x)  # SINK\n",
            "def f(sftp_client, x):\n    sftp_client.remove(x)  # SINK\n",
            "def f(storage, x):\n    storage.remove(x)  # SINK\n",
            "def f(self, x):\n    self.file_storage.remove(x)  # SINK\n",
            "def f(self, x):\n    self.filesystem.remove(x)  # SINK\n",
            "import smbclient\nsmbclient.remove(x)  # SINK\n",
            "import tensorflow as tf\ntf.io.gfile.remove(x)  # SINK\n",
            "def f(ssh, x):\n    ssh.open_sftp().remove(x)  # SINK\n",
            "def f(sb, x):\n    sb.storage.from_('b').remove([x])  # SINK\n",
        ],
    );
}

/// `os` stands somewhere in a value that the spelling is given (one hop).
#[test]
fn a_receiver_given_os_is_a_file_removal() {
    each(
        FILE,
        &[
            "def f(x):\n    c, n = os, 1\n    c.remove(x)  # SINK\n",
            "def f(x):\n    a = b = os\n    a.remove(x)  # SINK\n",
            "def f(x):\n    a = b = os\n    b.remove(x)  # SINK\n",
            "def f(x, override=None):\n    mod = override or os\n    mod.remove(x)  # SINK\n",
            "def f(x, fake=None):\n    mod = fake if fake else os\n    mod.remove(x)  # SINK\n",
            "def f(x, mod=os):\n    mod.remove(x)  # SINK\n",
            "def f(x, mod: Any = os):\n    mod.remove(x)  # SINK\n",
            "def f(x):\n    if (mod := os):\n        mod.remove(x)  # SINK\n",
            "def f(x):\n    with patched(os) as mod:\n        mod.remove(x)  # SINK\n",
            "def f(x):\n    for mod in (os, other):\n        mod.remove(x)  # SINK\n",
            "import os as system\ndef f(x):\n    mod = system\n    mod.remove(x)  # SINK\n",
            "import aiofiles.os\nasync def f(x):\n    mod = aiofiles.os\n    await mod.remove(x)  # SINK\n",
            "class S:\n    def __init__(self, m=None):\n        self.m = m or os\n    def f(self, x):\n        self.m.remove(x)  # SINK\n",
            // One of two values is `os`: the call may remove a file.
            "def f(x):\n    c = []\n    c = os\n    c.remove(x)  # SINK\n",
        ],
    );
}

/// The imports of the file name a file-system library, or something called a file system.
#[test]
fn an_unknown_receiver_counts_in_a_file_that_imports_a_file_system() {
    each(
        FILE,
        &[
            "import paramiko\nclass J:\n    def __init__(self, client: paramiko.SFTPClient):\n        self.client = client\n    def f(self, x):\n        self.client.remove(x)  # SINK\n",
            "def f(ssh, x):\n    import paramiko\n    c = ssh.open_sftp()\n    c.remove(x)  # SINK\n",
            "from paramiko.client import SSHClient\ndef f(c, x):\n    c.remove(x)  # SINK\n",
            "from fs.osfs import OSFS\ndef f(x):\n    home = OSFS('~')\n    home.remove(x)  # SINK\n",
            "import mailbox\ndef f(x):\n    box = mailbox.MH('in')\n    box.remove(x)  # SINK\n",
            "import fsspec\ndef f(u, x):\n    handle, path = fsspec.core.url_to_fs(u)\n    handle.remove(x)  # SINK\n",
            "from supabase import create_client\ndef f(bucket, x):\n    bucket.remove([x])  # SINK\n",
            "from google.cloud import storage\ndef f(c, x):\n    c.remove(x)  # SINK\n",
            "from .storage import build\ndef f(x):\n    build().remove(x)  # SINK\n",
            "from .backends import LocalFileSystem as L\ndef f(x):\n    L().remove(x)  # SINK\n",
        ],
    );
    each(
        None,
        &[
            // A proved collection stays one, and a logger too.
            "import paramiko\ndef f(x):\n    c = []\n    c.remove(x)  # SINK\n",
            "import paramiko\ndef f(c: set[str], x):\n    c.remove(x)  # SINK\n",
            "import paramiko\ndef f(self, x):\n    self.log.remove(x)  # SINK\n",
            // `os` is imported everywhere, and a word inside a name is none.
            "import os\ndef f(c, x):\n    c.remove(x)  # SINK\n",
            "import aiofiles.os\ndef f(c, x):\n    c.remove(x)  # SINK\n",
            "from .prefs import storages\ndef f(c, x):\n    c.remove(x)  # SINK\n",
            "import paramikolike\ndef f(c, x):\n    c.remove(x)  # SINK\n",
        ],
    );
}

/// main is silent on a logger in the chain, so the rule for `remove` is too.
#[test]
fn a_logger_in_the_chain_stays_silent() {
    each(
        None,
        &[
            "def f(self, x):\n    self.log.storage.remove(x)  # SINK\n",
            "def f(x):\n    logging.fs.remove(x)  # SINK\n",
        ],
    );
}

#[test]
fn a_collection_or_an_unknown_receiver_is_not_a_file_removal() {
    each(
        None,
        &[
            // The two of the issue.
            "class B:\n    def __init__(self):\n        self.items = []\n    def drop_one(self, x):\n        self.items.remove(x)  # SINK\n",
            "def f(tags, x):\n    tags.remove(x)  # SINK\n",
            // Forms counted in the pinned repositories.
            "import sys\nsys.path.remove(x)  # SINK\n",
            "import os\nfor root, dirs, files in os.walk(top):\n    dirs.remove(x)  # SINK\n",
            "import sqlalchemy as sa\nsa.event.remove(x, 'connect', cb)  # SINK\n",
            "def f(self, x):\n    self._connections.remove(x)  # SINK\n",
            "def f(self, x):\n    self._used_storages.remove(x)  # SINK\n",
            "def f(self, x):\n    self.remove(x)  # SINK\n",
            "def f(user, x):\n    user.groups.remove(x)  # SINK\n",
            "def f(cache, k, x):\n    cache[k].remove(x)  # SINK\n",
            "def f(q, x):\n    list(q).remove(x)  # SINK\n",
            // The words inside a longer name, and a plural.
            "def f(prefs, x):\n    prefs.remove(x)  # SINK\n",
            "def f(supported_os, x):\n    supported_os.remove(x)  # SINK\n",
            "def f(filesystems, x):\n    filesystems.remove(x)  # SINK\n",
            "import os.path as p\np.remove(x)  # SINK\n",
        ],
    );
}

#[test]
fn what_a_file_system_returns_is_not_a_file_system() {
    each(
        None,
        &[
            "import os\ndef f(d, x):\n    names = os.listdir(d)\n    names.remove(x)  # SINK\n",
            "def f(fs, d, x):\n    names = fs.listdir(d)\n    names.remove(x)  # SINK\n",
            "def f(self, x):\n    self.storage.keys.remove(x)  # SINK\n",
            "def f(x):\n    n, c = os, []\n    c.remove(x)  # SINK\n",
            "import os\ndef f(self, x):\n    self.env = dict(os.environ)\n    self.env.remove(x)  # SINK\n",
            "def f(self, x):\n    self.seen = scan(os=1)\n    self.seen.remove(x)  # SINK\n",
        ],
    );
}

#[test]
fn a_name_like_a_file_system_that_is_a_collection_is_not_one() {
    each(
        None,
        &[
            "def f(x):\n    storage = []\n    storage.remove(x)  # SINK\n",
            "def f(storage: set[str], x):\n    storage.remove(x)  # SINK\n",
        ],
    );
}

#[test]
fn a_bare_remove_of_another_origin_is_not_a_file_removal() {
    each(
        None,
        &[
            "def remove(x):\n    pass\nremove(x)  # SINK\n",
            "from .registry import remove\nremove(x)  # SINK\n",
            "def f(remove, x):\n    remove(x)  # SINK\n",
            "import os\nremove = os.listdir\nremove(x)  # SINK\n",
            "def f(self, x):\n    remove = self.items.remove\n    remove(x)  # SINK\n",
            "import os\nos.remove()  # SINK\n",
        ],
    );
}

/// No collection's `remove` takes these: `LocalPath.remove(rec, ignore_errors)` of pytest and
/// `py`, `os.remove(path, dir_fd)`. The other keywords of the pinned repositories are django's
/// `bulk` and pandas' `where`.
#[test]
fn a_keyword_of_a_file_removal_is_a_reason() {
    each(
        FILE,
        &[
            "def f(path):\n    path.remove(rec=1)  # SINK\n",
            "def f(self, path):\n    self.garbage(path).remove(ignore_errors=True)  # SINK\n",
            "def f(posix, x, d):\n    posix.remove(x, dir_fd=d)  # SINK\n",
        ],
    );
    each(
        None,
        &[
            "def f(books, b):\n    books.remove(b, bulk=False)  # SINK\n",
            "def f(store, k):\n    store.remove(k, where=\"a == 1\")  # SINK\n",
            "def f(names, rec):\n    names.remove(rec)  # SINK\n",
            "def f(names, o):\n    names.remove(o(rec=1))  # SINK\n",
            "def f(rec):\n    items = [1]\n    items.remove(rec=1)  # SINK\n",
        ],
    );
}

#[test]
fn py_and_fabric_are_file_system_libraries() {
    each(
        FILE,
        &[
            "import py\ndef f(p, x):\n    p.remove(x)  # SINK\n",
            "from fabric import Connection\ndef f(h, x):\n    c = Connection(h).sftp()\n    c.remove(x)  # SINK\n",
        ],
    );
}

#[test]
fn a_bare_remove_is_given_a_remover_whatever_it_was_imported_as() {
    each(
        FILE,
        &[
            "from os import remove as delete_file\nremove = delete_file\ndef f(x):\n    remove(x)  # SINK\n",
            "from paramiko import remove as gone\ndef f(x, remove=gone):\n    remove(x)  # SINK\n",
            "from .registry import remove\nremove = os.remove\ndef f(x):\n    remove(x)  # SINK\n",
            "from .registry import remove\ndef f(x):\n    remove = shutil.rmtree\n    remove(x)  # SINK\n",
        ],
    );
    each(
        None,
        &[
            "from .registry import remove as gone\nremove = gone\ndef f(x):\n    remove(x)  # SINK\n",
            "from .registry import remove\nother = os.remove\ndef f(x):\n    remove(x)  # SINK\n",
        ],
    );
}

#[test]
fn parentheses_do_not_hide_os_nor_the_object_of_a_member() {
    each(
        FILE,
        &[
            "import os as backend\ndef f(x):\n    (backend).remove(x)  # SINK\n",
            "def f(x, m):\n    m = (os)\n    ((m)).remove(x)  # SINK\n",
            "import os as backend\nremove = (backend).remove\ndef f(x):\n    remove(x)  # SINK\n",
        ],
    );
    each(
        None,
        &[
            "import os\ndef f(x, d):\n    names = (os).listdir(d)\n    names.remove(x)  # SINK\n",
            "import os\ndef f(x, d):\n    names = ((os)).environ\n    (names).remove(x)  # SINK\n",
        ],
    );
}
