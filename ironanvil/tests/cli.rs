use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::Path,
    process::{Command, Output, Stdio},
    thread,
    time::{Duration, Instant},
};

struct Reply {
    route: &'static str,
    content_type: &'static str,
    check: fn(&Value),
    body: String,
}

fn mock(replies: Vec<Reply>) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        for reply in replies {
            let deadline = Instant::now() + Duration::from_secs(10);
            let mut connection = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(err)
                        if err.kind() == std::io::ErrorKind::WouldBlock
                            && Instant::now() < deadline =>
                    {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(err) => panic!("Expected mock API request: {err}"),
                }
            };
            connection.set_nonblocking(false).unwrap();
            connection
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            let mut reader = BufReader::new(&mut connection);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert_eq!(line.trim_end(), format!("POST {} HTTP/1.1", reply.route));
            let mut length = None;
            loop {
                line.clear();
                assert!(reader.read_line(&mut line).unwrap() > 0);
                if line == "\r\n" {
                    break;
                }
                if let Some((key, value)) = line.split_once(':') {
                    if key.eq_ignore_ascii_case("content-length") {
                        length = Some(value.trim().parse().unwrap());
                    }
                }
            }
            let mut body = vec![0; length.unwrap()];
            reader.read_exact(&mut body).unwrap();
            (reply.check)(&serde_json::from_slice(&body).unwrap());
            write!(connection,
                "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                reply.content_type, reply.body.len()).unwrap();
            // Exercise framing when event delimiters or UTF-8 span writes.
            for chunk in reply.body.as_bytes().chunks(17) {
                connection.write_all(chunk).unwrap();
            }
        }
    });
    (url, server)
}

fn run(cwd: &Path, args: &[&str]) -> Output {
    let output = Command::new(env!("CARGO_BIN_EXE_ironanvil"))
        .current_dir(cwd)
        .env("IRONANVIL_HOME", cwd.join("state"))
        .env_remove("IRONANVIL_API_KEY")
        .env_remove("IRONANVIL_PROVIDER")
        .stdin(Stdio::null())
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn chat(message: Value) -> String {
    json!({"choices":[{"message":message,"finish_reason":"stop"}]}).to_string()
}

#[tokio::test]
async fn ink_interrupt_rejects_stale_approval_and_accepts_new_input() {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    let cwd = tempfile::tempdir().unwrap();
    let mut backend = tokio::process::Command::new(env!("CARGO_BIN_EXE_ironanvil"))
        .args([
            "--ink-backend",
            "--eval",
            "--provider",
            "custom",
            "--model",
            "mock",
            "--base-url",
            "http://127.0.0.1:1",
        ])
        .current_dir(cwd.path())
        .env("IRONANVIL_HOME", cwd.path().join("state"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut sender = backend.stdin.take().unwrap();
    let mut events = tokio::io::BufReader::new(backend.stdout.take().unwrap()).lines();
    tokio::time::timeout(Duration::from_secs(10), async {
        let mut replies = Vec::new();
        while let Some(line) = events.next_line().await.unwrap() {
            let event: Value = serde_json::from_str(&line).unwrap();
            let inputs = match event["type"].as_str().unwrap() {
                "session" => continue,
                "ready" if replies.len() < 2 => vec![json!({"type":"submit","text":"/clear"})],
                "ready" => break,
                "prompt" => {
                    assert_eq!(event["confirm"], true);
                    replies.push(event["id"].clone());
                    if replies.len() == 1 {
                        vec![json!({"type":"cancel"})]
                    } else {
                        assert_ne!(replies[0], replies[1]);
                        vec![
                            json!({"type":"answer","id":replies[0],"text":"y"}),
                            json!({"type":"answer","id":replies[1],"text":"n"}),
                        ]
                    }
                }
                "notice" => {
                    assert_eq!(event["text"], "Interrupted");
                    continue;
                }
                other => panic!("Unexpected event: {other}"),
            };
            for input in inputs {
                sender
                    .write_all(format!("{input}\n").as_bytes())
                    .await
                    .unwrap();
            }
        }
        assert_eq!(replies.len(), 2);
        drop(sender);
        assert!(backend.wait().await.unwrap().success());
    })
    .await
    .expect("Ink backend stopped responding");
}

#[test]
fn headless_write_and_resume_keep_the_tool_exchange() {
    let cwd = tempfile::tempdir().unwrap();
    let (url, server) = mock(vec![
        Reply {
            route: "/chat/completions",
            content_type: "application/json",
            check: |body| assert_eq!(body["messages"][1]["content"], "create a file"),
            body: chat(json!({"role":"assistant","content":null,"tool_calls":[{
                "id":"write_1","type":"function","function":{"name":"Write",
                    "arguments":"{\"file_path\":\"note.txt\",\"content\":\"hello\"}"}
            }]})),
        },
        Reply {
            route: "/chat/completions",
            content_type: "application/json",
            check: |body| {
                assert_eq!(body["messages"][3]["tool_call_id"], "write_1");
                assert_eq!(body["messages"][3]["content"], "Wrote 5 bytes");
            },
            body: chat(json!({"role":"assistant","content":"Created the file."})),
        },
        Reply {
            route: "/chat/completions",
            content_type: "application/json",
            check: |body| {
                assert_eq!(body["messages"][4]["content"], "Created the file.");
                assert_eq!(body["messages"][5]["content"], "continue working");
            },
            body: chat(json!({"role":"assistant","content":"Resumed."})),
        },
    ]);
    let common = [
        "--provider",
        "custom",
        "--base-url",
        &url,
        "--model",
        "mock",
        "--no-stream",
    ];
    let mut args = common.to_vec();
    args.extend(["--allow-writes", "create a file"]);
    let output = run(cwd.path(), &args);
    assert_eq!(
        String::from_utf8(output.stdout).unwrap().trim(),
        "Created the file."
    );
    assert_eq!(
        fs::read_to_string(cwd.path().join("note.txt")).unwrap(),
        "hello"
    );
    let mut args = common.to_vec();
    args.extend(["--continue", "continue working"]);
    let output = run(cwd.path(), &args);
    assert_eq!(String::from_utf8(output.stdout).unwrap().trim(), "Resumed.");
    assert!(String::from_utf8(run(cwd.path(), &["sessions"]).stdout)
        .unwrap()
        .contains("create a file"));
    server.join().unwrap();
}

#[test]
fn streams_messages_and_responses_protocols() {
    let cwd = tempfile::tempdir().unwrap();
    let sse = |events: Vec<Value>| {
        events
            .iter()
            .map(|event| format!("data: {event}\r\n\r\n"))
            .collect::<String>()
    };
    let (url, server) = mock(vec![
        Reply {
            route: "/messages",
            content_type: "text/event-stream",
            check: |body| assert_eq!(body["messages"][0]["role"], "user"),
            body: sse(vec![
                json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
                json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"你好"}}),
                json!({"type":"message_delta","delta":{"stop_reason":"end_turn"}}),
                json!({"type":"message_stop"}),
            ]),
        },
        Reply {
            route: "/responses",
            content_type: "text/event-stream",
            check: |body| {
                assert_eq!(body["input"][1]["role"], "user");
                assert_eq!(body["store"], false);
            },
            body: sse(vec![
                json!({"type":"response.output_text.delta","delta":"你好"}),
                json!({"type":"response.completed","response":{"status":"completed","output":[
                    {"type":"message","content":[{"type":"output_text","text":"你好"}]}
                ]}}),
            ]),
        },
    ]);
    let output = run(
        cwd.path(),
        &[
            "--provider",
            "anthropic",
            "--base-url",
            &url,
            "--model",
            "mock",
            "hello",
        ],
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap().trim(), "你好");
    let output = run(
        cwd.path(),
        &[
            "--provider",
            "custom",
            "--base-url",
            &format!("{url}/responses"),
            "--model",
            "mock",
            "hello",
        ],
    );
    assert_eq!(String::from_utf8(output.stdout).unwrap().trim(), "你好");
    server.join().unwrap();
}

#[test]
fn imported_interrupted_tool_is_reported_without_running_it() {
    let cwd = tempfile::tempdir().unwrap();
    let legacy = cwd.path().join("state.json");
    fs::write(
        &legacy,
        json!({
            "cwd":cwd.path(),"model":"mock","messages":[
                {"role":"user","content":"create a file"},
                {"role":"assistant","content":null,"tool_calls":[{
                    "id":"interrupted","type":"function","function":{"name":"Write",
                "arguments":"{\"file_path\":\"unexpected.txt\",\"content\":\"hello\"}"}
                }]}
            ]
        })
        .to_string(),
    )
    .unwrap();
    let id =
        String::from_utf8(run(cwd.path(), &["import-session", legacy.to_str().unwrap()]).stdout)
            .unwrap();
    let (url, server) = mock(vec![Reply {
        route: "/chat/completions",
        content_type: "application/json",
        check: |body| {
            assert_eq!(body["messages"][3]["tool_call_id"], "interrupted");
            assert!(body["messages"][3]["content"]
                .as_str()
                .unwrap()
                .starts_with("Tool interrupted."));
        },
        body: chat(json!({"role":"assistant","content":"Recovered."})),
    }]);
    let resume = format!("--continue={}", id.trim());
    run(
        cwd.path(),
        &[
            &resume,
            "--provider",
            "custom",
            "--base-url",
            &url,
            "--no-stream",
            "--allow-writes",
        ],
    );
    assert!(!cwd.path().join("unexpected.txt").exists());
    server.join().unwrap();
}
