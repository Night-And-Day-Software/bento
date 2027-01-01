use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Command, Stdio},
};

fn session(messages: Vec<Value>) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_parcel-lsp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for msg in messages {
        let text = msg.to_string();
        write!(input,"Content-Length: {}\r\nContent-Type: application/vscode-jsonrpc; charset=utf-8\r\n\r\n{}",text.len(),text).unwrap();
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let mut stream = BufReader::new(output.stdout.as_slice());
    let mut replies = vec![];
    loop {
        let mut header = String::new();
        if stream.read_line(&mut header).unwrap() == 0 {
            break;
        }
        let size = header
            .trim()
            .strip_prefix("Content-Length: ")
            .unwrap()
            .parse()
            .unwrap();
        let mut crlf = [0; 2];
        stream.read_exact(&mut crlf).unwrap();
        assert_eq!(&crlf, b"\r\n");
        let mut body = vec![0; size];
        stream.read_exact(&mut body).unwrap();
        replies.push(serde_json::from_slice(&body).unwrap());
    }
    replies
}

const URI: &str = "file:///demo.parcel";
fn request(id: i32, method: &str, line: usize, character: usize) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":method,"params":{"textDocument":{"uri":URI},"position":{"line":line,"character":character}}})
}
fn open(text: &str) -> Value {
    json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":URI,"languageId":"parcel","version":1,"text":text}}})
}
fn exit() -> Value {
    json!({"jsonrpc":"2.0","method":"exit"})
}

#[test]
fn diagnostics_track_utf16_edits_and_close() {
    let prefix = "declare main(){ const s=\"🚀\"; const v=";
    let column = prefix.encode_utf16().count();
    let replies = session(vec![
        request(1, "initialize", 0, 0),
        open(&format!("{prefix}missing}}")),
        json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":URI,"version":2},"contentChanges":[{"range":{"start":{"line":0,"character":column},"end":{"line":0,"character":column+7}},"text":"1"}]}}),
        json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":URI,"version":3},"contentChanges":[{"text":"declare main(){ proof {1} incorrect {return} }"}]}}),
        json!({"jsonrpc":"2.0","method":"textDocument/didClose","params":{"textDocument":{"uri":URI}}}),
        request(2, "shutdown", 0, 0),
        exit(),
    ]);
    assert_eq!(replies.len(), 6);
    assert_eq!(
        replies[0]["result"]["capabilities"]["textDocumentSync"]["change"],
        2
    );
    let first = &replies[1]["params"]["diagnostics"][0];
    assert_eq!(first["range"]["start"]["character"], column);
    assert!(
        first["message"]
            .as_str()
            .unwrap()
            .contains("unknown binding")
    );
    assert_eq!(replies[2]["params"]["diagnostics"], json!([]));
    assert!(
        replies[3]["params"]["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("expected boolean")
    );
    assert_eq!(replies[4]["params"]["diagnostics"], json!([]));
    assert_eq!(replies[5]["result"], Value::Null);
}

#[test]
fn navigation_completion_and_contract_help() {
    let source = "declare class C {\n x:int=0\n declare pub get(self:ref Self):int {\n proof {result>=0} incorrect {return 0}\n return self.x\n }\n}\ndeclare main(){\n const c=C {}\n const n=c.get()\n}";
    let replies = session(vec![
        request(1, "initialize", 0, 0),
        open(source),
        request(2, "textDocument/hover", 3, 10),
        request(3, "textDocument/definition", 9, 12),
        request(4, "textDocument/completion", 9, 11),
        request(5, "textDocument/documentSymbol", 0, 0),
        request(6, "textDocument/definition", 4, 13),
        request(7, "unsupported", 0, 0),
        request(8, "shutdown", 0, 0),
        exit(),
    ]);
    assert_eq!(replies[1]["params"]["diagnostics"], json!([]));
    assert!(
        replies[2]["result"]["contents"]["value"]
            .as_str()
            .unwrap()
            .contains("return value")
    );
    assert_eq!(replies[3]["result"]["range"]["start"]["line"], 2);
    let items = replies[4]["result"].as_array().unwrap();
    assert!(items.iter().any(|s| s["label"] == "get"));
    assert!(!items.iter().any(|s| s["label"] == "x"));
    assert!(
        replies[5]["result"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["name"] == "main")
    );
    assert_eq!(replies[6]["result"]["range"]["start"]["line"], 1);
    assert_eq!(replies[7]["error"]["code"], -32601);
}

#[test]
fn enum_members_and_exhaustiveness() {
    let messages = session(vec![
        request(1, "initialize", 0, 0),
        open("declare enum E { A; B(n:int) }\ndeclare main(){const e=E.A; match e {case A {}}}"),
        request(2, "textDocument/completion", 1, 25),
        request(3, "textDocument/definition", 1, 25),
        request(4, "shutdown", 0, 0),
        exit(),
    ]);
    assert!(
        messages[1]["params"]["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("missing B")
    );
    assert!(
        messages[2]["result"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["label"] == "B")
    );
    assert_eq!(messages[3]["result"]["range"]["start"]["line"], 0);
}

#[test]
fn trait_symbols_and_generic_diagnostics() {
    let source = include_str!("../../../../examples/generics.parcel");
    let (line, header) = source
        .lines()
        .enumerate()
        .find(|(_, s)| s.starts_with("declare display<"))
        .unwrap();
    let messages = session(vec![
        request(1, "initialize", 0, 0),
        open(source),
        request(2, "textDocument/documentSymbol", 0, 0),
        request(
            3,
            "textDocument/definition",
            line,
            header.find("Printable").unwrap() + 1,
        ),
        request(4, "shutdown", 0, 0),
        exit(),
    ]);
    assert_eq!(messages[1]["params"]["diagnostics"], json!([]));
    assert!(
        messages[2]["result"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["name"] == "Printable" && s["kind"] == 11)
    );
    assert_eq!(messages[3]["result"]["range"]["start"]["line"], 1);
}

#[test]
fn prelude_variant_completion_and_propagation() {
    let messages = session(vec![
        request(1, "initialize", 0, 0),
        open(
            "declare read(x:Result<int,string>):Result<int,string>{return Result.Ok(x?)}\ndeclare main(){}",
        ),
        request(2, "textDocument/completion", 0, 68),
        request(3, "shutdown", 0, 0),
        exit(),
    ]);
    assert_eq!(messages[1]["params"]["diagnostics"], json!([]));
    let items = messages[2]["result"].as_array().unwrap();
    for name in ["Ok", "Err"] {
        assert!(items.iter().any(|s| s["label"] == name && s["kind"] == 20));
    }
}

#[test]
fn import_navigation_uses_the_declaring_file() {
    let dir = std::env::temp_dir().join(format!("parcel editor {}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("util.parcel"),
        "declare hidden(){}\ndeclare pub answer():int{return 42}",
    )
    .unwrap();
    let base = format!("file://{}", dir.display()).replace(' ', "%20");
    let mut messages = vec![
        request(1, "initialize", 0, 0),
        open("@bake(util as nums)\ndeclare main(){nums.answer()}"),
        request(2, "textDocument/completion", 1, 20),
        request(3, "textDocument/definition", 1, 21),
        request(4, "shutdown", 0, 0),
        exit(),
    ];
    for msg in &mut messages[1..4] {
        msg["params"]["textDocument"]["uri"] = json!(format!("{base}/main.parcel"));
    }
    let replies = session(messages);
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(replies[1]["params"]["diagnostics"], json!([]));
    let items = replies[2]["result"].as_array().unwrap();
    assert!(items.iter().any(|i| i["label"] == "answer"));
    assert!(!items.iter().any(|i| i["label"] == "hidden"));
    assert_eq!(replies[3]["result"]["uri"], format!("{base}/util.parcel"));
    assert_eq!(replies[3]["result"]["range"]["start"]["line"], 1);
}

#[test]
fn test_blocks_are_checked_without_main_or_execution() {
    let replies = session(vec![
        request(1, "initialize", 0, 0),
        open("declare test { assert(false) }"),
        json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":URI,"version":2},"contentChanges":[{"text":"declare test { assert(missing) }"}]}}),
        request(2, "shutdown", 0, 0),
        exit(),
    ]);
    assert_eq!(replies[1]["params"]["diagnostics"], json!([]));
    assert!(
        replies[2]["params"]["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("unknown binding")
    );
}

#[test]
fn formatting_alias_and_interpolation_positions() {
    let text = "@bake(std.fmt as f)\ndeclare main() {\n    const n = 7\n    const label = f.format(\"{n} {}\", n)\n}";
    let replies = session(vec![
        request(1, "initialize", 0, 0),
        open(text),
        request(2, "textDocument/completion", 3, 20),
        request(3, "textDocument/hover", 3, 22),
        request(4, "textDocument/definition", 3, 29),
        json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":URI,"version":2},"contentChanges":[{"text":"declare main(){ const s = \"😀 {missing}\" }"}]}}),
        request(5, "shutdown", 0, 0),
        exit(),
    ]);
    assert_eq!(replies[1]["params"]["diagnostics"], json!([]));
    assert!(
        replies[2]["result"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["label"] == "format")
    );
    assert!(
        replies[3]["result"]["contents"]["value"]
            .as_str()
            .unwrap()
            .contains("fmt.format")
    );
    assert_eq!(replies[4]["result"]["range"]["start"]["line"], 2);
    assert_eq!(
        replies[5]["params"]["diagnostics"][0]["range"]["start"]["character"],
        31
    );
}

#[test]
fn shorthand_receiver_private_completion() {
    let messages = session(vec![
        request(1, "initialize", 0, 0),
        open(
            "struct A { x:int }\nimpl A {\ndeclare get(ref self):int {\nreturn self.x\n}\n}\ndeclare main() {}",
        ),
        request(2, "textDocument/completion", 3, 12),
        request(3, "shutdown", 0, 0),
        exit(),
    ]);
    assert_eq!(messages[1]["params"]["diagnostics"], json!([]));
    assert!(
        messages[2]["result"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["label"] == "x")
    );
}

#[test]
fn static_proof_diagnostic_tracks_the_failing_call() {
    let source = "@bake(std.compile)\ndeclare check(a:int):int { proof { a != 0 } incorrect { compile.prevent() }; return a }\ndeclare main() {\n check(5)\n check(0)\n}";
    let replies = session(vec![
        request(1, "initialize", 0, 0),
        open(source),
        json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":URI,"version":2},"contentChanges":[{"text":source.replace("check(0)", "var n = 1; check(n)")} ]}}),
        request(2, "shutdown", 0, 0),
        exit(),
    ]);
    let error = &replies[1]["params"]["diagnostics"][0];
    assert_eq!(error["range"]["start"]["line"], 4);
    assert!(error["message"].as_str().unwrap().contains("proof failed"));
    assert_eq!(replies[2]["params"]["diagnostics"], json!([]));
}
