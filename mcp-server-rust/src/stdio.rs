//! MCP over stdin and stdout: one JSON-RPC message per line. The first messages
//! decide which protocol generation the connection uses.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::sync::{Arc, Mutex};

use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, BufReader};
use tokio::task::JoinSet;

use crate::js;
use crate::protocol::{self, EnvelopeIssue, Message, Request, RpcError, Server, Source};

/// A longer line ends the connection.
const MAX_LINE: u64 = 10 * 1024 * 1024;

enum State {
    Opening,
    /// The client only asked what the server supports; it can still go either way.
    Probe(Arc<Server>),
    Legacy(Arc<Server>),
    Modern(Arc<Server>),
}

/// Answers still to be sent, by request id. Cancelling a request removes it here.
type Pending = Arc<Mutex<HashMap<String, u64>>>;

struct Connection<W> {
    source: Source,
    state: State,
    out: Arc<Mutex<W>>,
    pending: Pending,
    serial: u64,
    calls: JoinSet<()>,
    subscriptions: HashSet<String>,
}

fn send<W: Write>(out: &Mutex<W>, message: &Value) {
    let mut out = out.lock().expect("stdout");
    // A client that has gone away also closes stdin, which ends the main loop.
    let _ = writeln!(out, "{}", js::stringify(message)).and_then(|()| out.flush());
}

/// Serves until `input` ends. API calls that are still running then finish, but unanswered.
pub async fn serve<W: Write + Send + 'static>(source: Source, input: impl AsyncRead + Unpin, output: W) {
    let mut connection = Connection {
        source,
        state: State::Opening,
        out: Arc::new(Mutex::new(output)),
        pending: Arc::default(),
        serial: 0,
        calls: JoinSet::new(),
        subscriptions: HashSet::new(),
    };
    let mut input = BufReader::new(input);
    let mut line = Vec::new();
    loop {
        line.clear();
        match (&mut input).take(MAX_LINE).read_until(b'\n', &mut line).await {
            Ok(n) if n > 0 && (line.ends_with(b"\n") || (n as u64) < MAX_LINE) => {}
            _ => break,
        }
        if !line.ends_with(b"\n") {
            break;
        }
        let text = String::from_utf8_lossy(&line);
        if let Some(message) = js::parse(text.trim_end()).ok().and_then(|value| protocol::parse_message(&value)) {
            connection.receive(message).await;
        }
    }
    connection.pending.lock().expect("pending requests").clear();
    while connection.calls.join_next().await.is_some() {}
}

enum Opening {
    Legacy,
    Modern,
    BadEnvelope(EnvelopeIssue),
    Unsupported(String),
}

fn classify(method: &str, params: Option<&Value>) -> Opening {
    let is_handshake = method == "initialize" && !protocol::is_valid_modern_claim(params);
    if is_handshake || !protocol::has_claim(params) {
        return Opening::Legacy;
    }
    let issue = protocol::meta_of(params).and_then(|meta| protocol::envelope_issues(meta).into_iter().next());
    match (issue, protocol::claimed_version(params)) {
        (Some(issue), _) => Opening::BadEnvelope(issue),
        (None, Some(protocol::MODERN)) => Opening::Modern,
        (None, version) => Opening::Unsupported(version.unwrap_or("unknown").to_string()),
    }
}

impl<W: Write + Send + 'static> Connection<W> {
    fn send(&self, message: &Value) {
        send(&self.out, message);
    }

    fn fail(&self, id: &Value, error: RpcError) {
        self.send(&protocol::answer(id, Err(error)));
    }

    async fn receive(&mut self, message: Message) {
        let (request, method, params) = match message {
            Message::Response => return,
            Message::Request(request) => (Some(request.clone()), request.method, request.params),
            Message::Notification { method, params } => (None, method, params),
        };
        if !matches!(self.state, State::Legacy(_) | State::Modern(_))
            && !self.open(request.as_ref(), &method, params.as_ref()).await
        {
            return;
        }
        let Some(request) = request else {
            if method == "notifications/cancelled"
                && let Some(id) = params.as_ref().and_then(|p| p.get("requestId"))
            {
                self.subscriptions.remove(&js::stringify(id));
                self.pending.lock().expect("pending requests").remove(&js::stringify(id));
            }
            return;
        };
        match &self.state {
            State::Legacy(server) => self.answer(server.clone(), request, false).await,
            State::Probe(server) => self.answer(server.clone(), request, true).await,
            State::Modern(server) => {
                let server = server.clone();
                if request.method == "initialize" && !protocol::is_valid_modern_claim(request.params.as_ref()) {
                    let requested = request.params.as_ref().and_then(|p| p["protocolVersion"].as_str());
                    self.fail(&request.id, refuse_handshake(requested));
                } else if request.method == "subscriptions/listen" {
                    self.listen(&server, &request);
                } else {
                    self.answer(server, request, true).await;
                }
            }
            State::Opening => {}
        }
    }

    /// Settles the generation from an early message. False: the message needs no more work.
    async fn open(&mut self, request: Option<&Request>, method: &str, params: Option<&Value>) -> bool {
        let error = match classify(method, params) {
            Opening::BadEnvelope(issue) => RpcError::bad_envelope(&issue),
            Opening::Unsupported(version) => RpcError::unsupported_version(&version),
            Opening::Legacy => {
                self.state = State::Legacy(Arc::new(self.source.server().await));
                return true;
            }
            Opening::Modern => {
                let (server, probed) = match &self.state {
                    State::Probe(server) => (server.clone(), true),
                    _ => (Arc::new(self.source.server().await), false),
                };
                let is_probe = match request {
                    Some(request) => request.method == "server/discover",
                    None => probed,
                };
                self.state = if is_probe { State::Probe(server) } else { State::Modern(server) };
                return true;
            }
        };
        if let Some(request) = request {
            self.fail(&request.id, error);
        }
        false
    }

    /// Tool calls run side by side; everything else is answered at once.
    async fn answer(&mut self, server: Arc<Server>, request: Request, modern: bool) {
        if request.method != "tools/call" {
            let reply = server.reply(&request, modern).await;
            return self.send(&protocol::answer(&request.id, reply));
        }
        self.serial += 1;
        let (key, serial) = (js::stringify(&request.id), self.serial);
        self.pending.lock().expect("pending requests").insert(key.clone(), serial);
        let (out, pending) = (self.out.clone(), self.pending.clone());
        self.calls.spawn(async move {
            let reply = server.reply(&request, modern).await;
            let mut pending = pending.lock().expect("pending requests");
            if pending.get(&key) == Some(&serial) {
                pending.remove(&key);
                send(&out, &protocol::answer(&request.id, reply));
            }
        });
        while self.calls.try_join_next().is_some() {}
    }

    fn listen(&mut self, server: &Server, request: &Request) {
        let params = request.params.as_ref();
        let issue = match protocol::meta_of(params).filter(|_| protocol::has_claim(params)) {
            Some(meta) => protocol::envelope_issues(meta).into_iter().next(),
            None => Some(EnvelopeIssue {
                key: "_meta".into(),
                problem: format!("the per-request envelope is required on protocol revision {}", protocol::MODERN),
            }),
        };
        let version = protocol::claimed_version(params).unwrap_or("unknown");
        let outcome = if let Some(issue) = issue {
            Err(RpcError::new(-32602, format!("Invalid _meta envelope: {}: {}", issue.key, issue.problem)))
        } else if version != protocol::MODERN {
            Err(RpcError::unsupported_version(version))
        } else if self.subscriptions.len() >= protocol::MAX_SUBSCRIPTIONS {
            Err(protocol::subscription_limit())
        } else {
            server.honoured_subscriptions(params)
        };
        match outcome {
            Ok(honoured) => {
                self.subscriptions.insert(js::stringify(&request.id));
                self.send(&protocol::acknowledgement(&request.id, &honoured));
            }
            Err(error) => self.fail(&request.id, error),
        }
    }
}

fn refuse_handshake(requested: Option<&str>) -> RpcError {
    match requested {
        Some(version) => RpcError::unsupported_version(version),
        None => RpcError {
            code: -32022,
            message: "Unsupported protocol version: the request did not name a protocol version".into(),
            data: Some(serde_json::json!({"supported": [protocol::MODERN]})),
        },
    }
}
