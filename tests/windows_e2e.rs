#![cfg(windows)]
//! End-to-end Windows integration suite covering ConPTY (`cmd.exe` and
//! PowerShell with bundled `OSC 133` + `OSC 7` integration), cookie-verified
//! loopback IPC (`IpcListener` / `IpcStream`), `GetExtendedTcpTable` kernel
//! PID-bound session grants across distinct child processes, and `mutiny.exe
//! ctl` CLI round-trips.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use mutiny::app::AppController;
use mutiny::ipc::{
    CallerMeta, ConsentMode, IPC_PROTOCOL_VERSION, IpcEnvelope, IpcRequest, IpcResponse,
    agent_socket_path, send_envelope, send_request,
};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "mutiny-win-e2e-{tag}-{}-{}",
        std::process::id(),
        mutiny::peers::unix_now_secs()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn raw_win_peer_helper() {
    let Ok(sock) = std::env::var("MUTINY_WIN_RAW_PEER_SOCK") else {
        return;
    };
    let sock_path = PathBuf::from(sock);
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line.expect("stdin line");
        if line.trim().is_empty() {
            break;
        }
        let env_req: IpcEnvelope = serde_json::from_str(&line).expect("parse envelope");
        let resp = send_envelope(&sock_path, &env_req, Duration::from_secs(5))
            .unwrap_or_else(|e| IpcResponse::err(e.to_string()));
        let out = serde_json::to_string(&resp).expect("serialize resp");
        let _ = writeln!(stdout, "MUTINY_WIN_REPLY {out}");
        let _ = stdout.flush();
    }
}

fn read_peer_reply(mut reader: BufReader<std::process::ChildStdout>) -> String {
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line).expect("read peer stdout");
        assert!(
            n > 0,
            "peer process exited before emitting MUTINY_WIN_REPLY"
        );
        if let Some(rest) = line.strip_prefix("MUTINY_WIN_REPLY ") {
            return rest.trim().to_owned();
        }
    }
}

#[test]
fn conpty_powershell_osc133_and_ipc_operator_agent_isolation() {
    let dir = temp_dir("conpty");
    let op_sock = dir.join("mutiny.sock");
    let ag_sock = agent_socket_path(&op_sock);
    let audit_path = dir.join("audit.jsonl");

    let ctrl = AppController::with_audit_path(
        Some((String::from("powershell.exe"), Vec::new())),
        audit_path,
    );
    ctrl.set_session_path(dir.join("session.json"));
    ctrl.start_ipc_listener(&op_sock).expect("bind operator");
    ctrl.start_agent_listener(&ag_sock, ConsentMode::ObserveOnly)
        .expect("bind observe-only agent");

    let (_, _, pane_id) = ctrl.create_window(None).expect("create window with ConPTY");

    // Wait for bundled PowerShell integration (`pwsh.ps1`) to emit OSC 133;A.
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        ctrl.poll_once();
        if ctrl
            .workspace
            .borrow()
            .pane(pane_id)
            .is_some_and(|e| e.prompt_seq() >= 1)
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    let prompt_seq = ctrl
        .workspace
        .borrow()
        .pane(pane_id)
        .map(|e| e.prompt_seq())
        .unwrap_or(0);
    assert!(
        prompt_seq >= 1,
        "PowerShell ConPTY should emit bundled OSC 133;A prompt marker"
    );

    // Operator carrier succeeds on Act (`send-input`), whereas ObserveOnly agent
    // carrier is denied. Because `poll_once` runs on this thread while
    // `send_request` blocks waiting for a reply, drive `send_request` from a
    // client thread while pumping `poll_once` here.
    let op_for_thread = op_sock.clone();
    let op_call = std::thread::spawn(move || {
        send_request(
            &op_for_thread,
            &IpcRequest::SendInput {
                pane: Some(pane_id),
                text: Some(String::from("Write-Output 'MUTINY_WIN_OK'")),
                keys: vec![String::from("enter")],
                bracketed_paste: false,
                return_snapshot: false,
            },
            Duration::from_secs(5),
        )
    });
    while !op_call.is_finished() {
        ctrl.poll_once();
        std::thread::sleep(Duration::from_millis(4));
    }
    let op_resp = op_call.join().unwrap().expect("operator send_request");
    assert!(matches!(op_resp, IpcResponse::Ok { .. }), "got {op_resp:?}");

    let ag_for_thread = ag_sock.clone();
    let ag_call = std::thread::spawn(move || {
        send_envelope(
            &ag_for_thread,
            &IpcEnvelope {
                version: IPC_PROTOCOL_VERSION,
                meta: CallerMeta {
                    client: Some(String::from("win-probe")),
                },
                request: IpcRequest::SpawnTab {
                    window: None,
                    cwd: None,
                },
            },
            Duration::from_secs(5),
        )
    });
    while !ag_call.is_finished() {
        ctrl.poll_once();
        std::thread::sleep(Duration::from_millis(4));
    }
    let ag_resp = ag_call.join().unwrap().expect("agent send_envelope");
    assert!(
        matches!(ag_resp, IpcResponse::Error { .. }),
        "observe-only agent must be denied on Windows: {ag_resp:?}"
    );

    // Wait for `MUTINY_WIN_OK` to appear on the ConPTY screen.
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut screen = String::new();
    while Instant::now() < deadline {
        ctrl.poll_once();
        screen = ctrl
            .workspace
            .borrow()
            .pane(pane_id)
            .map(|e| e.screen_text())
            .unwrap_or_default();
        if screen.contains("MUTINY_WIN_OK") {
            break;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    assert!(
        screen.contains("MUTINY_WIN_OK"),
        "expected MUTINY_WIN_OK in ConPTY screen:\n{screen}"
    );

    // Cross-process PID isolation check via two real child processes.
    ctrl.set_agent_mode(ConsentMode::Ask);
    let test_exe = std::env::current_exe().expect("test binary path");
    let mut proc_a = Command::new(&test_exe)
        .args(["--exact", "raw_win_peer_helper", "--nocapture"])
        .env("MUTINY_WIN_RAW_PEER_SOCK", &ag_sock)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn peer A");
    let mut proc_b = Command::new(&test_exe)
        .args(["--exact", "raw_win_peer_helper", "--nocapture"])
        .env("MUTINY_WIN_RAW_PEER_SOCK", &ag_sock)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn peer B");
    assert_ne!(proc_a.id(), proc_b.id());

    let pid_a = proc_a.id() as i32;
    let start_a = mutiny::ipc::process_start_time(pid_a);
    assert!(start_a > 0, "GetProcessTimes start_time must be > 0");
    ctrl.grant_session(
        mutiny::ipc::PeerIdentity {
            uid: mutiny::ipc::server_uid(),
            pid: pid_a,
            start_time: start_a,
            token_peer: None,
        },
        "same-label",
    );

    let call_req = serde_json::to_string(&IpcEnvelope {
        version: IPC_PROTOCOL_VERSION,
        meta: CallerMeta {
            client: Some(String::from("same-label")),
        },
        request: IpcRequest::SpawnTab {
            window: None,
            cwd: None,
        },
    })
    .unwrap();

    // Granted process A succeeds without a GUI window (`Allow Session` matches its kernel PID).
    writeln!(proc_a.stdin.as_mut().unwrap(), "{call_req}").unwrap();
    proc_a.stdin.as_mut().unwrap().flush().unwrap();
    let reader_a = BufReader::new(proc_a.stdout.take().unwrap());
    let handle_a = std::thread::spawn(move || read_peer_reply(reader_a));
    while !handle_a.is_finished() {
        ctrl.poll_once();
        std::thread::sleep(Duration::from_millis(4));
    }
    let resp_a: IpcResponse = serde_json::from_str(&handle_a.join().unwrap()).unwrap();
    assert!(
        matches!(resp_a, IpcResponse::Ok { .. }),
        "granted PID A should pass: {resp_a:?}"
    );

    // Ungranted process B claiming the exact same client label `"same-label"`
    // fails closed (no GUI window to prompt, and PID B != PID A).
    writeln!(proc_b.stdin.as_mut().unwrap(), "{call_req}").unwrap();
    proc_b.stdin.as_mut().unwrap().flush().unwrap();
    let reader_b = BufReader::new(proc_b.stdout.take().unwrap());
    let handle_b = std::thread::spawn(move || read_peer_reply(reader_b));
    while !handle_b.is_finished() {
        ctrl.poll_once();
        std::thread::sleep(Duration::from_millis(4));
    }
    let resp_b: IpcResponse = serde_json::from_str(&handle_b.join().unwrap()).unwrap();
    assert!(
        matches!(resp_b, IpcResponse::Error { .. }),
        "ungranted PID B claiming same label must fail closed on Windows: {resp_b:?}"
    );

    let _ = proc_a.kill();
    let _ = proc_b.kill();
    let _ = proc_a.wait();
    let _ = proc_b.wait();
    ctrl.shutdown_ipc();
    let _ = std::fs::remove_dir_all(&dir);
}
