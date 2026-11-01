//! Actual stdio subprocesses and explicit disposable SQLite/server fixtures only.
use rowboat_core::{ConnectionProfile, Engine, SqliteFileOptions, SqliteOpenMode};
use rowboat_services::{AppState, Store};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

fn command(binary: &Path, state: &Path) -> Command {
    let mut command = Command::new(binary);
    for key in [
        "ROWBOAT_URL",
        "KEEL_URL",
        "ROWBOAT_PASSWORD",
        "KEEL_PASSWORD",
        "KEEL_DATA_DIR",
        "ROWBOAT_SSH_KNOWN_HOSTS",
        "KEEL_SSH_KNOWN_HOSTS",
    ] {
        command.env_remove(key);
    }
    command.env("ROWBOAT_DATA_DIR", state);
    command
}
fn binary() -> PathBuf {
    env!("CARGO_BIN_EXE_rowboatctl").into()
}

struct Client {
    child: Child,
    input: Option<ChildStdin>,
    messages: Receiver<Value>,
    pending: BTreeMap<u64, Value>,
    next: u64,
    stderr: PathBuf,
    _state: tempfile::TempDir,
    connection_id: Option<String>,
}
impl Client {
    fn spawn(binary: &Path, args: &[&str]) -> Self {
        Self::configured(binary, args, vec![], None)
    }
    fn configured(
        binary: &Path,
        args: &[&str],
        profiles: Vec<ConnectionProfile>,
        password: Option<&str>,
    ) -> Self {
        let state = tempfile::tempdir().unwrap();
        let connection_id = profiles.first().map(|profile| profile.id.clone());
        if !profiles.is_empty() {
            Store::open_at(state.path().join("state"))
                .unwrap()
                .save(&AppState {
                    connections: profiles,
                    ..Default::default()
                })
                .unwrap();
        }
        let stderr = state.path().join("stderr");
        let mut command = command(binary, &state.path().join("state"));
        if let Some(password) = password {
            command.env("ROWBOAT_PASSWORD", password);
        }
        let mut child = command
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(std::fs::File::create(&stderr).unwrap())
            .spawn()
            .unwrap();
        let input = child.stdin.take();
        let output = child.stdout.take().unwrap();
        let (sender, messages) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                let Ok(line) = line else {
                    break;
                };
                let value = serde_json::from_str(&line)
                    .unwrap_or_else(|_| panic!("Non-protocol output on MCP stdout"));
                if sender.send(value).is_err() {
                    break;
                }
            }
        });
        Self {
            child,
            input,
            messages,
            pending: BTreeMap::new(),
            next: 1,
            stderr,
            _state: state,
            connection_id,
        }
    }
    fn database(path: &Path, options: &[&str]) -> Self {
        Self::saved(&binary(), vec![file_profile(path)], options, None)
    }
    fn saved(
        binary: &Path,
        profiles: Vec<ConnectionProfile>,
        options: &[&str],
        password: Option<&str>,
    ) -> Self {
        let mut args = vec!["mcp"];
        args.extend_from_slice(options);
        Self::configured(binary, &args, profiles, password)
    }
    fn send(&mut self, value: Value) {
        let input = self.input.as_mut().unwrap();
        serde_json::to_writer(&mut *input, &value).unwrap();
        input.write_all(b"\n").unwrap();
        input.flush().unwrap();
    }
    fn request(&mut self, method: &str, params: Value) -> u64 {
        let id = self.next;
        self.next += 1;
        self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}));
        id
    }
    fn receive(&mut self, id: u64) -> Value {
        if let Some(value) = self.pending.remove(&id) {
            return value;
        }
        loop {
            let value = self
                .messages
                .recv_timeout(Duration::from_secs(12))
                .unwrap_or_else(|error| {
                    panic!(
                        "MCP response timeout/EOF: {error}; stderr={}",
                        std::fs::read_to_string(&self.stderr).unwrap()
                    )
                });
            if value["id"] == id {
                return value;
            }
            if let Some(id) = value["id"].as_u64() {
                self.pending.insert(id, value);
            }
        }
    }
    fn rpc(&mut self, method: &str, params: Value) -> Value {
        let id = self.request(method, params);
        self.receive(id)
    }
    fn initialize(&mut self, version: &str) -> Value {
        let value = self.rpc("initialize",json!({"protocolVersion":version,"capabilities":{},"clientInfo":{"name":"rowboat-disposable-test","version":"1"}}));
        assert!(value.get("error").is_none(), "{value}");
        self.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        value
    }
    fn tool(&mut self, name: &str, mut arguments: Value) -> Value {
        if name != "list_connections"
            && arguments.get("connection_id").is_none()
            && let Some(id) = &self.connection_id
        {
            arguments["connection_id"] = json!(id);
        }
        self.raw_tool(name, arguments)
    }
    fn raw_tool(&mut self, name: &str, arguments: Value) -> Value {
        let value = self.rpc("tools/call", json!({"name":name,"arguments":arguments}));
        assert!(value.get("error").is_none(), "{value}");
        let result = &value["result"];
        assert_eq!(
            serde_json::from_str::<Value>(result["content"][0]["text"].as_str().unwrap()).unwrap(),
            result["structuredContent"]
        );
        result.clone()
    }
    fn query(&mut self, sql: &str) -> Value {
        self.tool("query", json!({"sql":sql}))["structuredContent"].clone()
    }
    fn query_request(&mut self, sql: &str) -> u64 {
        self.request("tools/call", json!({"name":"query","arguments":{"connection_id":self.connection_id.as_ref().unwrap(),"sql":sql}}))
    }
    fn finish(&mut self) -> std::process::ExitStatus {
        drop(self.input.take());
        let start = Instant::now();
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status;
            }
            assert!(
                start.elapsed() < Duration::from_secs(9),
                "MCP failed to stop after stdin EOF"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

fn file_profile(path: &Path) -> ConnectionProfile {
    ConnectionProfile {
        name: "MCP SQLite fixture".into(),
        engine: Engine::Sqlite,
        host: String::new(),
        port: 0,
        database: String::new(),
        username: String::new(),
        ssl_mode: "disable".into(),
        file: Some(SqliteFileOptions {
            path: path.to_owned(),
            mode: SqliteOpenMode::OpenExisting,
        }),
        ..Default::default()
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn fixture(root: &Path) -> PathBuf {
    let path = root.join("fixture.sqlite");
    let result = command(&binary(), &root.join("setup-state"))
        .args(["--database-file",path.to_str().unwrap(),"--create","query","--sql",
            "CREATE TABLE parent(id INTEGER PRIMARY KEY, name TEXT); CREATE TABLE child(id INTEGER PRIMARY KEY,parent_id INTEGER REFERENCES parent(id)); INSERT INTO parent VALUES(1,'kept'); CREATE VIEW parent_view AS SELECT id,name FROM parent",
            "--format","json-envelope"]).output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    path
}

#[test]
fn mcp_handshake_tools_are_offline_strict_and_do_not_create_missing_files() {
    for version in ["2025-03-26", "2025-06-18", "2025-11-25", "2026-07-28"] {
        let root = tempfile::tempdir().unwrap();
        let missing = root.path().join("missing.sqlite");
        let mut client = Client::database(&missing, &[]);
        let initialized = client.initialize(version);
        assert_eq!(initialized["result"]["serverInfo"]["name"], "rowboatctl");
        assert_eq!(
            initialized["result"]["protocolVersion"],
            if version == "2026-07-28" {
                "2025-11-25"
            } else {
                version
            }
        );
        assert!(initialized["result"]["capabilities"]["tools"].is_object());
        let listed = client.rpc("tools/list", json!({}));
        let tools = listed["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 10);
        for tool in tools {
            assert_eq!(tool["annotations"]["readOnlyHint"], true);
            assert_eq!(tool["inputSchema"]["additionalProperties"], false);
        }
        assert!(client.child.try_wait().unwrap().is_none());
        assert!(!missing.exists());
        let connections = client.tool("list_connections", json!({}));
        assert_eq!(
            connections["structuredContent"]["items"][0]["id"],
            client.connection_id.as_deref().unwrap()
        );
        assert!(!missing.exists());
        let failure = client.query("SELECT 1");
        assert_eq!(failure["error"]["code"], "connection_error");
        assert!(!missing.exists());
        assert!(client.finish().success());
        assert!(std::fs::read_to_string(&client.stderr).unwrap().is_empty());
    }
}

#[test]
fn mcp_real_sqlite_catalog_query_exact_cells_paging_and_explain() {
    let root = tempfile::tempdir().unwrap();
    let path = fixture(root.path());
    let mut client = Client::database(&path, &[]);
    client.initialize("2025-11-25");
    let info = client.tool("connection_info", json!({}));
    assert_eq!(info["structuredContent"]["read_only"], true);
    assert!(info["structuredContent"].get("password").is_none());
    let schemas = client.tool("list_schemas", json!({}));
    assert!(
        schemas["structuredContent"]["items"]
            .as_array()
            .unwrap()
            .contains(&json!("main"))
    );
    let tables = client.tool("list_tables", json!({"schema":"main","limit":1}));
    assert_eq!(
        tables["structuredContent"]["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(tables["structuredContent"]["next_offset"], 1);
    assert_eq!(tables["structuredContent"]["truncated"], true);
    let structure = client.tool("table_structure", json!({"schema":"main","table":"parent"}));
    assert_eq!(structure["isError"], false);
    assert_eq!(
        structure["structuredContent"]["structure"]["columns"][0]["name"],
        "id"
    );
    let relations = client.tool("relationships", json!({"schema":"main","table":"child"}));
    assert_eq!(
        relations["structuredContent"]["relationships"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let query = client.query(
        "SELECT 9223372036854775807 AS exact, X'00ff' AS bytes, NULL AS missing, '' AS empty",
    );
    assert_eq!(
        query["results"][0]["rows"][0],
        json!(["9223372036854775807",{"$binary":"00ff"},null,""])
    );
    assert_eq!(query["results"][0]["complete"], true);
    assert_eq!(query["results"][0]["truncated"], false);
    let plan = client.tool("explain", json!({"sql":"SELECT id FROM parent WHERE id=1"}));
    assert_eq!(plan["isError"], false, "{plan}");
    assert_eq!(plan["structuredContent"]["analyze"], false);
    let unsupported = client.tool("list_objects", json!({"schema":"main","kind":"Procedure"}));
    assert_eq!(unsupported["isError"], true);
    assert!(client.finish().success());
    assert!(std::fs::read_to_string(&client.stderr).unwrap().is_empty());
}

#[test]
fn mcp_readonly_default_rejects_controls_mutations_hidden_batches_and_target_injection() {
    let root = tempfile::tempdir().unwrap();
    let path = fixture(root.path());
    let mut client = Client::database(&path, &[]); // --read-only is intentionally absent
    client.initialize("2025-11-25");
    for sql in [
        "INSERT INTO parent VALUES(2,'bad')",
        "DELETE FROM parent",
        "SELECT 1; DELETE FROM parent",
        "SELECT ';'; /* hidden */ UPDATE parent SET name='bad'",
        "WITH x AS (SELECT 1) DELETE FROM parent",
        "BEGIN",
        "COMMIT",
        "ROLLBACK",
        "PRAGMA writable_schema=ON",
        "ATTACH DATABASE ':memory:' AS escaped",
        "CALL procedure()",
        "EXPLAIN ANALYZE SELECT * FROM parent",
        "SELECT 1 INTO OUTFILE '/tmp/rowboat-must-not-write'",
    ] {
        let result = client.tool("query", json!({"sql":sql}));
        assert_eq!(result["isError"], true, "{sql}: {result}");
    }
    let invalid = client.tool(
        "query",
        json!({"sql":"SELECT 1","url":"mysql://somewhere/other"}),
    );
    assert_eq!(
        invalid["structuredContent"]["error"]["code"],
        "invalid_arguments"
    );
    assert!(
        client
            .rpc("tools/call", json!({"name":"execute_write","arguments":{}}))
            .get("error")
            .is_some()
    );
    assert!(
        client
            .rpc("tools/list", json!({"cursor":"invented"}))
            .get("error")
            .is_some()
    );
    assert_eq!(
        client.query("SELECT id,name FROM parent")["results"][0]["rows"],
        json!([["1", "kept"]])
    );
    assert!(client.finish().success());
}

#[test]
fn mcp_saved_profiles_are_read_only_scoped_and_never_modified_or_implicitly_created() {
    let root = tempfile::tempdir().unwrap();
    let path = fixture(root.path());
    for missing in [false, true] {
        let target = if missing {
            root.path().join("must-not-create.sqlite")
        } else {
            path.clone()
        };
        let selected = ConnectionProfile {
            name: "Selected".into(),
            engine: Engine::Sqlite,
            read_only: false,
            file: Some(SqliteFileOptions {
                path: target.clone(),
                mode: SqliteOpenMode::CreateIfMissing,
            }),
            ..Default::default()
        };
        let other = ConnectionProfile {
            name: "Unrelated private connection".into(),
            ..Default::default()
        };
        let mut client = Client::saved(&binary(), vec![selected.clone(), other.clone()], &[], None);
        let directory = client._state.path().join("state");
        let before = std::fs::read(directory.join("state.json")).unwrap();
        client.initialize("2025-11-25");
        let listed = client.tool("list_connections", json!({}));
        assert_eq!(
            listed["structuredContent"]["items"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        if missing {
            assert_eq!(
                client.query("SELECT 1")["error"]["code"],
                "connection_error"
            );
            assert!(!target.exists());
        } else {
            let result = client.tool("connection_info", json!({}));
            assert!(!result.to_string().contains("Unrelated private connection"));
            assert_eq!(result["structuredContent"]["read_only"], true);
            assert_eq!(client.query("DELETE FROM parent")["ok"], false);
            assert_eq!(
                client.query("SELECT name FROM parent")["results"][0]["rows"],
                json!([["kept"]])
            );
        }
        assert!(client.finish().success());
        assert_eq!(std::fs::read(directory.join("state.json")).unwrap(), before);
    }
}

#[test]
fn mcp_lists_all_saved_ids_routes_exactly_and_refreshes_without_eager_connections() {
    let first_root = tempfile::tempdir().unwrap();
    let second_root = tempfile::tempdir().unwrap();
    let first_path = fixture(first_root.path());
    let second_path = fixture(second_root.path());
    let update = command(&binary(), &second_root.path().join("setup-state"))
        .args([
            "--database-file",
            second_path.to_str().unwrap(),
            "query",
            "--sql",
            "UPDATE parent SET name='second database'",
            "--format",
            "json-envelope",
        ])
        .output()
        .unwrap();
    assert!(update.status.success());
    let mut first = file_profile(&first_path);
    let mut second = file_profile(&second_path);
    first.name = "Duplicate display name".into();
    second.name = first.name.clone();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let unused = ConnectionProfile {
        name: "Unreachable and must not be probed".into(),
        host: "127.0.0.1".into(),
        port: listener.local_addr().unwrap().port(),
        ssl_key: Some("/private/key-path-must-not-leak".into()),
        ..Default::default()
    };
    let mut client = Client::spawn(&binary(), &["mcp"]);
    client.initialize("2025-11-25");
    assert_eq!(
        client.tool("list_connections", json!({}))["structuredContent"]["items"],
        json!([])
    );
    let store = Store::open_at(client._state.path().join("state")).unwrap();
    let mut state = AppState {
        connections: vec![first.clone(), second.clone(), unused.clone()],
        last_connection_id: Some(unused.id.clone()),
        ..Default::default()
    };
    state.history.push(rowboat_services::HistoryEntry {
        sql: "private-history-must-not-leak".into(),
        ..Default::default()
    });
    store.save(&state).unwrap();
    let before = std::fs::read(store.path().join("state.json")).unwrap();
    let listed = client.tool("list_connections", json!({"limit":1}));
    assert_eq!(listed["structuredContent"]["total_visible"], 3);
    assert_eq!(listed["structuredContent"]["next_offset"], 1);
    let all = client.tool("list_connections", json!({}));
    let items = all["structuredContent"]["items"].as_array().unwrap();
    for id in [&first.id, &second.id, &unused.id] {
        assert!(items.iter().any(|item| item["id"] == *id));
    }
    assert!(!all.to_string().contains("key-path-must-not-leak"));
    assert!(!all.to_string().contains("private-history-must-not-leak"));
    assert!(
        items
            .iter()
            .all(|item| item.get("ssh").is_none() && item.get("ssl_key").is_none())
    );
    let tools = client.rpc("tools/list", json!({}));
    for tool in tools["result"]["tools"].as_array().unwrap() {
        if tool["name"] != "list_connections" {
            assert!(
                tool["inputSchema"]["required"]
                    .as_array()
                    .unwrap()
                    .contains(&json!("connection_id"))
            );
            assert_eq!(
                client.raw_tool(tool["name"].as_str().unwrap(), json!({}))["structuredContent"]["error"]
                    ["code"],
                "invalid_arguments"
            );
        }
    }
    assert_eq!(
        client.raw_tool("query", json!({"sql":"SELECT 1"}))["structuredContent"]["error"]["code"],
        "invalid_arguments"
    );
    assert_eq!(
        client.raw_tool(
            "query",
            json!({"connection_id":first.name,"sql":"SELECT 1"})
        )["structuredContent"]["error"]["code"],
        "connection_error"
    );
    for (id, expected) in [
        (&first.id, "kept"),
        (&second.id, "second database"),
        (&first.id, "kept"),
    ] {
        let result = client.raw_tool(
            "query",
            json!({"connection_id":id,"sql":"SELECT name FROM parent"}),
        );
        assert_eq!(
            result["structuredContent"]["results"][0]["rows"],
            json!([[expected]])
        );
        assert_eq!(result["structuredContent"]["connection_id"], *id);
    }
    assert_eq!(
        std::fs::read(store.path().join("state.json")).unwrap(),
        before
    );
    // Deleted IDs never fall back to another profile whose display name is that ID.
    second.name = first.id.clone();
    state.connections = vec![second.clone(), unused];
    store.save(&state).unwrap();
    assert_eq!(
        client.raw_tool("query", json!({"connection_id":first.id,"sql":"SELECT 1"}))["structuredContent"]
            ["error"]["code"],
        "connection_error"
    );
    assert_eq!(
        client.tool("list_connections", json!({}))["structuredContent"]["total_visible"],
        2
    );
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock,
        "Listing and selecting another ID must not probe unused endpoints"
    );
    assert!(client.finish().success());
}

#[test]
fn mcp_ambiguous_saved_ids_and_corrupt_stores_fail_closed_without_caching() {
    let root = tempfile::tempdir().unwrap();
    let path = fixture(root.path());
    let first = file_profile(&path);
    let mut duplicate = first.clone();
    duplicate.name = "Another display name".into();
    let mut client = Client::saved(&binary(), vec![first.clone(), duplicate], &[], None);
    client.initialize("2025-11-25");
    assert_eq!(
        client.tool("list_connections", json!({}))["structuredContent"]["error"]["code"],
        "store_error"
    );
    assert_eq!(
        client.query("SELECT 1")["error"]["code"],
        "connection_error"
    );
    let store = Store::open_at(client._state.path().join("state")).unwrap();
    std::fs::write(
        store.path().join("state.json"),
        b"not-json-private-store-details",
    )
    .unwrap();
    let failed = client.tool("list_connections", json!({}));
    assert_eq!(failed["structuredContent"]["error"]["code"], "store_error");
    assert!(!failed.to_string().contains("private-store-details"));
    store
        .save(&AppState {
            connections: vec![first],
            ..Default::default()
        })
        .unwrap();
    assert_eq!(
        client.tool("list_connections", json!({}))["structuredContent"]["total_visible"],
        1
    );
    assert_eq!(client.query("SELECT 1")["ok"], true);
    assert!(client.finish().success());
}

#[cfg(target_os = "linux")]
#[test]
fn mcp_sessions_are_opened_on_demand_and_leave_no_idle_sqlite_handles() {
    let root = tempfile::tempdir().unwrap();
    let path = fixture(root.path());
    let mut client = Client::database(&path, &["--timeout", "200ms"]);
    let no_handles = |pid| {
        let start = Instant::now();
        loop {
            let held = std::fs::read_dir(format!("/proc/{pid}/fd"))
                .unwrap()
                .flatten()
                .filter_map(|entry| std::fs::read_link(entry.path()).ok())
                .any(|target| target.to_string_lossy().starts_with(path.to_str().unwrap()));
            if !held {
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(2),
                "MCP kept an idle database/WAL/shared-memory handle after its tool completed"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    client.initialize("2025-11-25");
    no_handles(client.child.id());
    assert_eq!(client.tool("list_connections", json!({}))["isError"], false);
    no_handles(client.child.id());
    for _ in 0..3 {
        assert_eq!(client.query("SELECT 1")["ok"], true);
        no_handles(client.child.id());
    }
    assert_eq!(
        client.tool("table_structure", json!({"schema":"main","table":"parent"}))["isError"],
        false
    );
    no_handles(client.child.id());
    assert_eq!(client.query("SELECT * FROM absent_table")["ok"], false);
    no_handles(client.child.id());
    assert_eq!(client.query(SLOW)["error"]["code"], "timeout");
    no_handles(client.child.id());
    assert_eq!(
        client.query("SELECT name FROM parent")["results"][0]["rows"],
        json!([["kept"]])
    );
    no_handles(client.child.id());
    assert!(
        client.child.try_wait().unwrap().is_none(),
        "Only the database session should close, not the MCP process"
    );
    assert!(client.finish().success());
}

#[test]
fn mcp_query_bounds_and_database_failures_are_honest_and_server_remains_usable() {
    let root = tempfile::tempdir().unwrap();
    let path = fixture(root.path());
    let mut client = Client::database(&path, &[]);
    client.initialize("2025-11-25");
    let result = client.tool("query",json!({"sql":"WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<500) SELECT x FROM n","limit":3}));
    let result = &result["structuredContent"]["results"][0];
    assert_eq!(result["rows_returned"], 3);
    assert_eq!(result["rows_seen"], 500);
    assert_eq!(result["truncated"], true);
    assert_eq!(result["complete"], true);
    let failure = client.tool("query", json!({"sql":"SELECT * FROM nonexistent"}));
    assert_eq!(failure["isError"], true, "{failure}");
    assert_eq!(failure["structuredContent"]["ok"], false);
    let huge = client.tool("query", json!({"sql":"SELECT printf('%070000d',1)"}));
    assert_eq!(
        huge["isError"], true,
        "Oversized cells must not be silently represented as complete"
    );
    assert_eq!(
        client.query("SELECT 7")["results"][0]["rows"],
        json!([["7"]])
    );
    assert!(client.finish().success());
}

#[test]
fn mcp_encoded_response_limit_counts_json_escaping_and_never_replays_the_query() {
    let root = tempfile::tempdir().unwrap();
    let path = fixture(root.path());
    let mut client = Client::database(&path, &[]);
    client.initialize("2025-11-25");
    let result=client.tool("query",json!({"sql":"WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<300) SELECT replace(printf('%0512d',0),'0',char(1)) FROM n","limit":300}));
    assert_eq!(result["isError"], true);
    assert_eq!(
        result["structuredContent"]["error"]["code"],
        "response_limit"
    );
    assert_eq!(client.query("SELECT 1")["ok"], true);
    assert!(client.finish().success());
}

#[test]
fn mcp_input_frame_limit_discards_an_oversized_line_and_accepts_the_next_request() {
    let root = tempfile::tempdir().unwrap();
    let path = fixture(root.path());
    let mut client = Client::database(&path, &[]);
    client.initialize("2025-11-25");
    let input = client.input.as_mut().unwrap();
    input.write_all(&vec![b' '; 130 * 1024]).unwrap();
    input.write_all(b"\n").unwrap();
    input.flush().unwrap();
    assert_eq!(
        client.query("SELECT 13")["results"][0]["rows"],
        json!([["13"]])
    );
    assert!(client.finish().success());
}

#[test]
fn mcp_closed_and_stalled_output_have_bounded_process_shutdown() {
    let root = tempfile::tempdir().unwrap();
    let path = fixture(root.path());
    let profile = file_profile(&path);
    let state = root.path().join("output-state");
    Store::open_at(&state)
        .unwrap()
        .save(&AppState {
            connections: vec![profile.clone()],
            ..Default::default()
        })
        .unwrap();
    for stalled in [false, true] {
        let mut child = command(&binary(), &state)
            .args(["mcp"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut input = child.stdin.take().unwrap();
        let output = child.stdout.take().unwrap();
        if stalled {
            let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"output-test","version":"1"}}});
            writeln!(input, "{init}").unwrap();
            writeln!(
                input,
                "{}",
                json!({"jsonrpc":"2.0","method":"notifications/initialized"})
            )
            .unwrap();
            writeln!(input,"{}",json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"query","arguments":{"connection_id":profile.id,"sql":"WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<1000) SELECT printf('%0512d',x) FROM n","limit":1000}}})).unwrap();
            input.flush().unwrap();
        } else {
            drop(output);
        }
        let start = Instant::now();
        loop {
            if child.try_wait().unwrap().is_some() {
                break;
            }
            if start.elapsed() > Duration::from_secs(10) {
                let _ = child.kill();
                let _ = child.wait();
                panic!("MCP stayed alive with unavailable output");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        drop(input);
    }
}

#[test]
fn mcp_sdk_generated_protocol_errors_cannot_stall_unread_stdout_forever() {
    let root = tempfile::tempdir().unwrap();
    let mut child = command(&binary(), root.path())
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let _unread_output = child.stdout.take().unwrap();
    let (release, hold_input_open) = mpsc::channel::<()>();
    let writer = std::thread::spawn(move || {
        let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"protocol-error-output-test","version":"1"}}});
        let _ = writeln!(input, "{init}");
        let _ = writeln!(
            input,
            "{}",
            json!({"jsonrpc":"2.0","method":"notifications/initialized"})
        );
        for _ in 0..4096 {
            if input
                .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":{},\"method\":123}\n")
                .is_err()
            {
                return;
            }
        }
        // EOF must not be what stops the server, even on unusually large pipes.
        let _ = hold_input_open.recv();
    });
    let started = Instant::now();
    let stopped = loop {
        if child.try_wait().unwrap().is_some() {
            break true;
        }
        if started.elapsed() > Duration::from_secs(10) {
            let _ = child.kill();
            let _ = child.wait();
            break false;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    drop(release);
    writer.join().unwrap();
    assert!(
        stopped,
        "SDK-generated Invalid Request responses bypassed the output deadline"
    );
}

const SLOW: &str = "WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<1000000000) SELECT sum(x) FROM n";

#[test]
fn mcp_deadline_cancels_owned_query_then_accepts_another_fresh_session() {
    let root = tempfile::tempdir().unwrap();
    let path = fixture(root.path());
    let mut client = Client::database(&path, &["--timeout", "200ms"]);
    client.initialize("2025-11-25");
    let began = Instant::now();
    let timeout = client.tool("query", json!({"sql":SLOW}));
    assert_eq!(timeout["structuredContent"]["error"]["code"], "timeout");
    assert!(began.elapsed() < Duration::from_secs(5));
    assert_eq!(
        client.query("SELECT name FROM parent")["results"][0]["rows"],
        json!([["kept"]])
    );
    assert!(client.finish().success());
}

#[test]
fn mcp_protocol_cancellation_busy_guard_and_ping_do_not_cancel_another_request() {
    let root = tempfile::tempdir().unwrap();
    let path = fixture(root.path());
    let mut client = Client::database(&path, &[]);
    client.initialize("2025-11-25");
    let slow = client.query_request(SLOW);
    std::thread::sleep(Duration::from_millis(80));
    assert!(client.rpc("ping", json!({})).get("result").is_some());
    assert_eq!(client.tool("list_connections", json!({}))["isError"], false);
    let busy = client.tool("query", json!({"sql":"SELECT 1"}));
    assert_eq!(busy["structuredContent"]["error"]["code"], "busy");
    client.send(json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":slow,"reason":"disposable test cancellation"}}));
    let start = Instant::now();
    loop {
        let result = client.query("SELECT 11");
        if result["error"]["code"] != "busy" {
            assert_eq!(result["results"][0]["rows"], json!([["11"]]));
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(client.finish().success());
}

#[test]
fn mcp_eof_and_sigterm_stop_active_work_without_waiting_for_query_deadline() {
    let root = tempfile::tempdir().unwrap();
    let path = fixture(root.path());
    for terminate in [false, true] {
        let mut client = Client::database(&path, &[]);
        client.initialize("2025-11-25");
        client.query_request(SLOW);
        std::thread::sleep(Duration::from_millis(80));
        let start = Instant::now();
        if terminate {
            assert_eq!(
                unsafe { libc::kill(client.child.id() as i32, libc::SIGTERM) },
                0
            );
        }
        let status = client.finish();
        if terminate {
            assert_eq!(status.code(), Some(143));
        } else {
            assert!(status.success());
        }
        assert!(start.elapsed() < Duration::from_secs(8));
    }
}

#[test]
fn mcp_invalid_startup_is_credential_free_and_never_writes_protocol_noise() {
    let state = tempfile::tempdir().unwrap();
    for args in [
        vec!["--connection", "Selected", "mcp"],
        vec!["--url", "mysql://localhost/rowboat", "mcp"],
        vec!["--database-file", "missing.sqlite", "mcp"],
        vec!["--database-file", "missing.sqlite", "--create", "mcp"],
        vec!["--database-file", "missing.sqlite", "mcp", "--timeout", "0"],
    ] {
        let out = command(&binary(), state.path())
            .args(args)
            .output()
            .unwrap();
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mcp_official_sdk_client_discovers_and_calls_the_actual_stdio_server() {
    use rmcp::{ServiceExt, model::CallToolRequestParams};
    let root = tempfile::tempdir().unwrap();
    let path = fixture(root.path());
    let profile = file_profile(&path);
    Store::open_at(root.path().join("sdk-state"))
        .unwrap()
        .save(&AppState {
            connections: vec![profile.clone()],
            ..Default::default()
        })
        .unwrap();
    let mut command =
        tokio::process::Command::from(command(&binary(), &root.path().join("sdk-state")));
    let mut child = command
        .args(["mcp"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let service =
        ().serve((child.stdout.take().unwrap(), child.stdin.take().unwrap()))
            .await
            .unwrap();
    let tools = service.peer().list_tools(None).await.unwrap();
    assert_eq!(tools.tools.len(), 10);
    let connections = service
        .peer()
        .call_tool(CallToolRequestParams::new("list_connections"))
        .await
        .unwrap()
        .into_typed::<Value>()
        .unwrap();
    assert_eq!(connections["items"][0]["id"], profile.id);
    let result = service
        .peer()
        .call_tool(
            CallToolRequestParams::new("query").with_arguments(
                json!({"connection_id":profile.id,"sql":"SELECT name FROM parent"})
                    .as_object()
                    .unwrap()
                    .clone(),
            ),
        )
        .await
        .unwrap();
    let result = result.into_typed::<Value>().unwrap();
    assert_eq!(result["results"][0]["rows"], json!([["kept"]]));
    service.cancel().await.unwrap();
    assert!(
        tokio::time::timeout(Duration::from_secs(9), child.wait())
            .await
            .unwrap()
            .unwrap()
            .success()
    );
}

#[test]
#[ignore = "Explicit disposable PostgreSQL15435/MySQL13309 only; creates unique schemas and routines"]
fn mcp_live_postgres_mysql_inspection_native_readonly_and_cancellation() {
    use rowboat_core::{ConnectionProfile, Database, Engine, sql::quote_ident};
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    for engine in [Engine::Postgres, Engine::MySql] {
        let (port, user) = if engine == Engine::Postgres {
            (15435, "postgres")
        } else {
            (13309, "root")
        };
        let profile = ConnectionProfile {
            engine,
            host: "127.0.0.1".into(),
            port,
            database: "rowboat".into(),
            username: user.into(),
            ssl_mode: "disable".into(),
            ..Default::default()
        };
        let db = runtime
            .block_on(Database::connect(&profile, "rowboat-test"))
            .unwrap();
        let schema = format!(
            "mcp_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        );
        let ns = quote_ident(engine, &schema);
        runtime
            .block_on(db.query(&format!("CREATE SCHEMA {ns}"), 0))
            .unwrap();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            runtime
                .block_on(db.query(
                    &format!(
                        "CREATE TABLE {ns}.guard(calls INTEGER); INSERT INTO {ns}.guard VALUES(0)"
                    ),
                    0,
                ))
                .unwrap();
            let procedure = if engine == Engine::Postgres {
                format!(
                    "CREATE PROCEDURE {ns}.never_run() LANGUAGE SQL AS 'UPDATE {ns}.guard SET calls=calls+1'"
                )
            } else {
                format!("CREATE PROCEDURE {ns}.never_run() UPDATE {ns}.guard SET calls=calls+1")
            };
            runtime.block_on(db.query(&procedure, 0)).unwrap();
            let function = if engine == Engine::Postgres {
                format!(
                    "CREATE FUNCTION {ns}.try_write() RETURNS integer LANGUAGE plpgsql AS $$ BEGIN UPDATE {ns}.guard SET calls=calls+1; RETURN 1; END $$"
                )
            } else {
                format!(
                    "CREATE FUNCTION {ns}.try_write() RETURNS INTEGER DETERMINISTIC MODIFIES SQL DATA BEGIN UPDATE {ns}.guard SET calls=calls+1; RETURN 1; END"
                )
            };
            runtime.block_on(db.query(&function, 0)).unwrap();
            let mut client =
                Client::saved(&binary(), vec![profile.clone()], &[], Some("rowboat-test"));
            client.initialize("2025-11-25");
            let info = client.tool("connection_info", json!({}));
            assert_eq!(info["isError"], false, "{info}");
            assert!(
                !info["structuredContent"]["object_kinds"]
                    .as_array()
                    .unwrap()
                    .contains(&json!("Role")),
                "MCP must not advertise object kinds rejected by its tool schemas"
            );
            let objects = client.tool("list_objects", json!({"schema":schema,"kind":"Procedure"}));
            assert_eq!(objects["isError"], false, "{objects}");
            let identity = objects["structuredContent"]["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|id| id["name"] == "never_run")
                .unwrap();
            let inspected=client.tool("object_definition",json!({"schema":schema,"kind":"Procedure","name":"never_run","signature":identity["signature"],"parent":identity["parent"]}));
            assert_eq!(inspected["isError"], false, "{inspected}");
            assert!(
                inspected["structuredContent"]["definition"]
                    .as_str()
                    .unwrap()
                    .contains("never_run")
            );
            let blocked = client.tool("query", json!({"sql":format!("SELECT {ns}.try_write()") }));
            assert_eq!(
                blocked["isError"], true,
                "Native read-only mode must reject function writes: {blocked}"
            );
            let guard = client.query(&format!("SELECT calls FROM {ns}.guard"));
            assert_eq!(
                guard["results"][0]["rows"],
                json!([["0"]]),
                "Inspection and denied writes must never mutate the guard"
            );
            let explained = client.tool(
                "explain",
                json!({"sql":format!("SELECT calls FROM {ns}.guard")}),
            );
            assert_eq!(explained["isError"], false, "{explained}");
            assert!(client.finish().success());
            let mut timeout = Client::saved(
                &binary(),
                vec![profile.clone()],
                &["--timeout", "500ms"],
                Some("rowboat-test"),
            );
            timeout.initialize("2025-11-25");
            let sleep = if engine == Engine::Postgres {
                "SELECT pg_sleep(10)"
            } else {
                "SELECT SLEEP(10)"
            };
            assert_eq!(timeout.query(sleep)["error"]["code"], "timeout");
            assert_eq!(
                timeout.query("SELECT 1")["results"][0]["rows"],
                json!([["1"]])
            );
            assert!(timeout.finish().success());
        }));
        let cleanup = if engine == Engine::Postgres {
            format!("DROP SCHEMA {ns} CASCADE")
        } else {
            format!("DROP DATABASE {ns}")
        };
        runtime.block_on(db.query(&cleanup, 0)).unwrap();
        if let Err(panic) = result {
            std::panic::resume_unwind(panic);
        }
    }
}

#[test]
#[ignore = "Explicit disposable PostgreSQL15435/MySQL13309 only; observes exact test-session IDs"]
fn mcp_live_all_saved_engines_open_fresh_sessions_and_close_them_while_server_stays_alive() {
    use rowboat_core::Database;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let profiles = vec![
        ConnectionProfile {
            engine: Engine::Postgres,
            host: "127.0.0.1".into(),
            port: 15435,
            database: "rowboat".into(),
            username: "postgres".into(),
            ssl_mode: "disable".into(),
            ..Default::default()
        },
        ConnectionProfile {
            engine: Engine::MySql,
            host: "127.0.0.1".into(),
            port: 13309,
            database: "rowboat".into(),
            username: "root".into(),
            ssl_mode: "disable".into(),
            ..Default::default()
        },
    ];
    let observers = profiles
        .iter()
        .map(|profile| {
            runtime
                .block_on(Database::connect(profile, "rowboat-test"))
                .unwrap()
        })
        .collect::<Vec<_>>();
    let mut client = Client::saved(&binary(), profiles.clone(), &[], Some("rowboat-test"));
    client.initialize("2025-11-25");
    assert_eq!(
        client.tool("list_connections", json!({}))["structuredContent"]["total_visible"],
        2
    );
    let mut previous = BTreeMap::new();
    for index in [0, 1, 0, 1] {
        let profile = &profiles[index];
        let sql = if profile.engine == Engine::Postgres {
            "SELECT pg_backend_pid()"
        } else {
            "SELECT CONNECTION_ID()"
        };
        let result = client.raw_tool("query", json!({"connection_id":profile.id,"sql":sql}));
        assert_eq!(result["isError"], false, "{result}");
        let backend: u64 = result["structuredContent"]["results"][0]["rows"][0][0]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        if let Some(old) = previous.insert(profile.id.clone(), backend) {
            assert_ne!(
                old, backend,
                "MCP must not keep a pooled physical session between calls"
            );
        }
        let inspect = if profile.engine == Engine::Postgres {
            format!("SELECT COUNT(*) FROM pg_stat_activity WHERE pid={backend}")
        } else {
            format!("SELECT COUNT(*) FROM information_schema.PROCESSLIST WHERE ID={backend}")
        };
        let start = Instant::now();
        loop {
            let rows = runtime
                .block_on(observers[index].query(&inspect, 1))
                .unwrap();
            if rows[0].rows[0][0] == rowboat_core::Cell::Text("0".into()) {
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(2),
                "MCP left backend {backend} open while idle"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(client.child.try_wait().unwrap().is_none());
    }
    assert!(client.finish().success());
}

/// Measures the actual server, not the test client's allocations or inherited
/// pre-exec high-water mark. Supply an optimized binary for meaningful numbers.
#[test]
#[ignore = "Linux-only measurement; ROWBOAT_MCP_BENCH_BINARY must name a locally built release CLI"]
fn mcp_memory_measurement() {
    #[cfg(target_os = "linux")]
    {
        let path = std::env::var_os("ROWBOAT_MCP_BENCH_BINARY")
            .expect("Set ROWBOAT_MCP_BENCH_BINARY to target/release/rowboatctl");
        let binary = std::fs::canonicalize(path).unwrap();
        let root = tempfile::tempdir().unwrap();
        let database = fixture(root.path());
        let mut client = Client::saved(&binary, vec![file_profile(&database)], &[], None);
        client.initialize("2025-11-25");
        let memory = |pid| {
            let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap();
            ["VmRSS:", "VmHWM:"].map(|key| {
                status
                    .lines()
                    .find(|line| line.starts_with(key))
                    .unwrap()
                    .split_whitespace()
                    .nth(1)
                    .unwrap()
                    .parse::<u64>()
                    .unwrap()
            })
        };
        println!(
            "MCP after_initialize rss_kib,hwm_kib={:?}",
            memory(client.child.id())
        );
        assert_eq!(client.tool("list_connections", json!({}))["isError"], false);
        println!(
            "MCP after_list_connections rss_kib,hwm_kib={:?}",
            memory(client.child.id())
        );
        assert_eq!(client.query("SELECT 1")["ok"], true);
        println!(
            "MCP after_one_query rss_kib,hwm_kib={:?}",
            memory(client.child.id())
        );
        for _ in 0..100 {
            assert_eq!(client.query("SELECT 1")["ok"], true);
        }
        println!(
            "MCP after_101_queries rss_kib,hwm_kib={:?}",
            memory(client.child.id())
        );
        let result=client.tool("query",json!({"sql":"WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<1000) SELECT x,printf('%01024d',x) FROM n","limit":1000}));
        assert_eq!(result["structuredContent"]["results"][0]["truncated"], true);
        println!(
            "MCP after_bounded_large_query rss_kib,hwm_kib={:?}",
            memory(client.child.id())
        );
        assert!(client.finish().success());
    }
}
