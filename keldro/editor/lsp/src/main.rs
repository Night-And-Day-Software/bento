//! Single-file Keldro language server. Stdout is reserved for LSP frames.
mod document;

use document::Document;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::{self, BufRead, Write},
    process::ExitCode,
};

fn frame(input: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut length = None;
    let mut header = String::new();
    loop {
        header.clear();
        if input.read_line(&mut header)? == 0 {
            return Ok(None);
        }
        if header.trim().is_empty() {
            break;
        }
        if let Some((key, value)) = header.split_once(':')
            && key.eq_ignore_ascii_case("Content-Length")
        {
            length = value.trim().parse::<usize>().ok();
        }
    }
    let size = length
        .filter(|n| *n <= 32 * 1024 * 1024)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid Content-Length"))?;
    let mut bytes = vec![0; size];
    input.read_exact(&mut bytes)?;
    Ok(Some(bytes))
}

fn send(output: &mut impl Write, message: Value) -> io::Result<()> {
    let data = message.to_string();
    write!(output, "Content-Length: {}\r\n\r\n{}", data.len(), data)?;
    output.flush()
}

fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

#[derive(Default)]
struct Server {
    initialized: bool,
    shutdown: bool,
    documents: HashMap<String, Document>,
}
impl Server {
    fn handle(&mut self, msg: &Value) -> Option<Value> {
        let method = msg["method"].as_str()?;
        let params = &msg["params"];
        let item = &params["textDocument"];
        let id = &msg["id"];
        let uri = item["uri"].as_str().unwrap_or_default();
        if self.shutdown || (!self.initialized && method != "initialize") {
            return msg.get("id").map(|_| {
                if self.shutdown {
                    error(id, -32600, "Server has shut down")
                } else {
                    error(id, -32002, "Server not initialized")
                }
            });
        }
        if msg.get("id").is_none() {
            let diagnostics = match method {
                "textDocument/didOpen" => {
                    let doc =
                        Document::new(item["text"].as_str()?.into(), item["version"].as_i64()?);
                    self.documents.insert(uri.into(), doc);
                    self.documents.get_mut(uri)?.diagnostics(uri)
                }
                "textDocument/didChange" => {
                    let doc = self.documents.get_mut(uri)?;
                    let version = item["version"].as_i64()?;
                    if version <= doc.version {
                        return None;
                    }
                    doc.change(params["contentChanges"].as_array()?, version)?;
                    doc.diagnostics(uri)
                }
                "textDocument/didClose" => {
                    self.documents.remove(uri);
                    vec![]
                }
                _ => return None,
            };
            let mut fields = json!({"uri":uri,"diagnostics":diagnostics});
            if let Some(doc) = self.documents.get(uri) {
                fields["version"] = json!(doc.version)
            }
            return Some(
                json!({"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":fields}),
            );
        }
        let result = match method {
            "initialize" if !self.initialized => {
                self.initialized = true;
                json!({"capabilities":{
                    "positionEncoding":"utf-16",
                    "textDocumentSync":{"openClose":true,"change":2},
                    "hoverProvider":true,"definitionProvider":true,
                    "completionProvider":{"triggerCharacters":["."]},
                    "documentSymbolProvider":true
                },"serverInfo":{"name":"keldro-lsp","version":env!("CARGO_PKG_VERSION")}})
            }
            "initialize" => return Some(error(id, -32600, "Already initialized")),
            "shutdown" => {
                self.shutdown = true;
                Value::Null
            }
            "textDocument/documentSymbol"
            | "textDocument/hover"
            | "textDocument/definition"
            | "textDocument/completion" => {
                let Some(doc) = self.documents.get(uri) else {
                    return Some(error(id, -32602, "Document is not open"));
                };
                doc.query(method, uri, &params["position"])
            }
            _ => return Some(error(id, -32601, "Method not found")),
        };
        Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }
}

fn main() -> io::Result<ExitCode> {
    let mut server = Server::default();
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    while let Some(bytes) = frame(&mut input)? {
        let msg: Value = match serde_json::from_slice(&bytes) {
            Ok(msg) => msg,
            Err(_) => {
                send(&mut output, error(&Value::Null, -32700, "Parse error"))?;
                continue;
            }
        };
        if msg["method"] == "exit" {
            return Ok(if server.shutdown {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            });
        }
        if let Some(response) = server.handle(&msg) {
            send(&mut output, response)?
        }
    }
    Ok(ExitCode::SUCCESS)
}
