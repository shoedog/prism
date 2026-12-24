//! `write(..)` and `send(..)` in Python: the finding is strong only with a reason to be a web
//! response (#1014).
//!
//! This is the one weak grade without a proof (see `strength.rs`). Of the 117 findings of these
//! names read by hand, 8 write a web response; the others go to files, sockets, consoles, signals
//! and lists. Nothing is silenced: without a reason the finding is a `suggestion`. A reason is one
//! of:
//!
//! - the file imports a web framework or a web server, or imports the package plainly and names
//!   the web module through it (`import tornado`, `tornado.web.RequestHandler`);
//! - the last word after `_` of the receiver's last name is a response (`response`, `api_resp`,
//!   `self.wfile`; not `apiResponse`);
//! - an argument is a dictionary, written in the call, that holds a `type` starting with `http.`
//!   or `websocket.` at any depth, as an ASGI message does.

use super::callee::{args, chain_names, literal_string, walk, Callee, Src};
use std::collections::BTreeMap;
use tree_sitter::Node;

/// Packages and modules whose importer may answer a web request. These occur in the pinned
/// repositories: aiohttp's, asgiref, django's, fastapi, flask, http.server, sanic, starlette,
/// twisted.web, uvicorn, werkzeug, wsgiref, xmlrpc.server; the others come from knowledge of the
/// libraries. Not here: clients (`requests`, `http.client`, `aiohttp` without `web`).
const WEB_MODULES: &[&str] = &[
    "BaseHTTPServer",
    "aiohttp.web",
    "aiohttp.web_response",
    "asgiref.typing",
    "bottle",
    "channels",
    "cherrypy",
    "django.http",
    "django.shortcuts",
    "django.template.response",
    "django.views",
    "falcon",
    "fastapi",
    "flask",
    "flask_socketio",
    "gevent.pywsgi",
    "http.server",
    "litestar",
    "pyramid",
    "quart",
    "rest_framework",
    "sanic",
    "starlette",
    "tornado.web",
    "tornado.websocket",
    "twisted.web",
    "uvicorn",
    "webapp2",
    "webob",
    "werkzeug",
    "wsgiref",
    "xmlrpc.server",
];
/// Last word of a name that stands for a response.
const RESPONSES: &[&str] = &["response", "resp", "res", "reply", "wfile"];

/// `path`, a dotted module or member, is one of `WEB_MODULES` or lies in one.
pub(super) fn is_web_module(path: &str) -> bool {
    WEB_MODULES.iter().any(|m| {
        path.strip_prefix(m)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    })
}

/// The file names a web module through a package that it imports plainly. `packages`: what such an
/// import binds (`tornado` by `import tornado.ioloop`, `t` for `tornado` by `import tornado as t`).
pub(super) fn names_web_module(
    p: Src<'_>,
    root: Node<'_>,
    packages: &BTreeMap<String, String>,
) -> bool {
    let holds_one = |package: &String| {
        WEB_MODULES.iter().any(|m| {
            m.strip_prefix(package.as_str())
                .is_some_and(|rest| rest.starts_with('.'))
        })
    };
    if !packages.values().any(holds_one) {
        return false;
    }
    let mut found = false;
    walk(root, &mut |n| {
        if n.kind() == "attribute" && !found {
            found = p
                .node_text(&n)
                .split_once('.')
                .is_some_and(|(local, member)| {
                    packages
                        .get(local)
                        .is_some_and(|package| is_web_module(&format!("{package}.{member}")))
                });
        }
    });
    found
}

/// Something says that the call `c` answers a web request. `web_file`: the imports of the file.
pub(super) fn may_answer_a_request(p: Src<'_>, web_file: bool, c: &Callee<'_>) -> bool {
    let named = c.receiver.is_some_and(|r| {
        chain_names(p, r).last().is_some_and(|name| {
            let name = name.to_ascii_lowercase();
            RESPONSES.contains(&name.rsplit('_').next().unwrap_or(&name))
        })
    });
    web_file || named || is_asgi_message(p, c)
}

/// An argument is a dictionary that holds `"type": "http..."` or `"type": "websocket..."`.
fn is_asgi_message(p: Src<'_>, c: &Callee<'_>) -> bool {
    let text = |pair: Node<'_>, field| {
        pair.child_by_field_name(field)
            .and_then(|n| literal_string(p, n))
            .unwrap_or_default()
            .to_string()
    };
    let mut found = false;
    for argument in args(c.call)
        .into_iter()
        .filter(|a| a.kind() == "dictionary")
    {
        walk(argument, &mut |n| {
            found |= n.kind() == "pair" && text(n, "key") == "type" && {
                let value = text(n, "value");
                value.starts_with("http.") || value.starts_with("websocket.")
            };
        });
    }
    found
}
