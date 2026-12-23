//! `x.remove(..)` in Python is a file removal only when `x` is a file system (#1158): `os`
//! under any import name, or a receiver whose name, value or type says file system. Lists, sets
//! and unknown receivers say nothing. Every `# SINK` line is classified, in source order.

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

#[test]
fn a_receiver_bound_to_a_file_system_is_a_file_removal() {
    each(
        FILE,
        &[
            "def f(ssh, x):\n    c = ssh.open_sftp()\n    c.remove(x)  # SINK\n",
            "def f(ssh, x):\n    with ssh.open_sftp() as c:\n        c.remove(x)  # SINK\n",
            "def f(t, x):\n    c = paramiko.SFTPClient.from_transport(t)\n    c.remove(x)  # SINK\n",
            "def f(self, x):\n    c = self.storage\n    c.remove(x)  # SINK\n",
            "def f(c: paramiko.SFTPClient, x):\n    c.remove(x)  # SINK\n",
            "def f(x, c: Optional['AbstractFileSystem'] = None):\n    c.remove(x)  # SINK\n",
            "class S:\n    def __init__(self, ssh):\n        self.c = ssh.open_sftp()\n    def f(self, x):\n        self.c.remove(x)  # SINK\n",
            "def f(x):\n    c, n = os, 1\n    c.remove(x)  # SINK\n",
            "def f(ssh, x):\n    if (c := ssh.open_sftp()):\n        c.remove(x)  # SINK\n",
            // One of two values is a file system: the call may remove a file.
            "def f(ssh, x):\n    c = []\n    c = ssh.open_sftp()\n    c.remove(x)  # SINK\n",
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
            "import os\nos.remove()  # SINK\n",
        ],
    );
}
