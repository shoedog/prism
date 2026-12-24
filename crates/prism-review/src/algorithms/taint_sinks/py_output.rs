//! `write(..)` and `send(..)` in Python: the finding is strong only with a reason to be a web
//! response (#1014).
//!
//! This is the one weak grade without a proof (see `strength.rs`). Of the 117 findings of these
//! names in the pinned repositories, read by hand, 8 write a web response; the others go to
//! files, sockets, consoles, signals and lists. Nothing is silenced: without a reason the
//! finding is a `suggestion`. A reason is one of:
//!
//! - the file imports a web framework or a web server;
//! - the receiver is called a response (`response`, `api_resp`, `self.wfile`);
//! - the argument is an ASGI message (`{"type": "http.response.body", ..}`).

use super::callee::{args, chain_names, literal_string, walk, Callee, Src};

/// Packages and modules whose importer may answer a web request. From knowledge of the
/// libraries: django, flask, http.server, starlette and werkzeug occur in the pinned
/// repositories. Not here: clients (`requests`, `http.client`, `aiohttp` without `web`).
const WEB_MODULES: &[&str] = &[
    "BaseHTTPServer",
    "aiohttp.web",
    "asgiref.typing",
    "bottle",
    "channels",
    "cherrypy",
    "django.http",
    "django.shortcuts",
    "django.views",
    "falcon",
    "fastapi",
    "flask",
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

/// An argument is a dictionary with `"type": "http..."` or `"type": "websocket..."`.
fn is_asgi_message(p: Src<'_>, c: &Callee<'_>) -> bool {
    let text = |pair: tree_sitter::Node<'_>, field| {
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
