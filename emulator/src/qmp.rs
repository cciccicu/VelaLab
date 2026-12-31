//! Each monitor has one owner, so event notifications never consume a reply.
use crate::{Probe, timestamp};
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::ops::Range;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader, Lines};
use tokio::net::{
    TcpStream,
    tcp::{OwnedReadHalf, OwnedWriteHalf},
};

const CAPABILITIES: &str = "qmp_capabilities";

fn page_scan() -> (&'static str, Value) {
    (
        "qom-get",
        json!({"path":"/machine/btss","property":"page-scan"}),
    )
}

fn decode_run_and_scan(status: &Value, scan: &Value) -> Result<(String, bool)> {
    let state = status["status"].as_str().context("QMP 状态无效")?;
    Ok((
        state.to_owned(),
        scan.as_bool().context("QMP 蓝牙扫描状态无效")?,
    ))
}

fn has_reply_fields(value: &Value) -> bool {
    ["id", "return", "error"]
        .iter()
        .any(|k| value.get(*k).is_some())
}

pub(crate) fn socket_port(chardevs: &Value, label: &str) -> Result<u16> {
    chardevs
        .as_array()
        .and_then(|list| list.iter().find(|dev| dev["label"] == label))
        .and_then(|dev| dev["filename"].as_str())
        .and_then(|file| file.strip_prefix("disconnected:tcp:127.0.0.1:"))
        .and_then(|address| address.split_once(','))
        .filter(|(_, options)| options.split(',').any(|opt| opt == "server=on"))
        .map(|(port, _)| port)
        .and_then(|port| port.parse().ok())
        .filter(|&port| port != 0)
        .with_context(|| format!("QEMU 没有提供 {label} 的本地监听端口"))
}

pub struct Monitor<R, W> {
    lines: Lines<BufReader<R>>,
    output: W,
    request_id: u64,
    pub reason: Option<String>,
}

pub type Socket = Monitor<OwnedReadHalf, OwnedWriteHalf>;

/// Only a negative acknowledgement with the matching request ID proves
/// QEMU refused the command. A lost or malformed reply remains uncertain.
#[derive(Debug)]
pub(crate) struct Rejected(String);

impl std::fmt::Display for Rejected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Rejected {}

// x-query-ram in the pinned qemu-miwear accepts ordinary RAM only. These
// limits bound one monitor command, not the size of the guest's memory.
pub(crate) const RAM_BYTES: usize = 1 << 20;
pub(crate) const RAM_RANGES: usize = 256;

/// Each worker channel has its own socket and owner. A failed or
/// cancelled exchange drops that socket with any pending replies. Only a
/// subsequent, explicitly requested operation may open a fresh connection.
pub struct Endpoint {
    port: u16,
    idle: Option<Socket>,
}

impl Endpoint {
    pub fn new(port: u16) -> Self {
        Self { port, idle: None }
    }

    /// Reuse a channel only after a complete exchange. Cancellation or
    /// an error must discard the socket together with any pending replies.
    pub async fn exchange<T>(
        &mut self,
        run: impl AsyncFnOnce(&mut Socket) -> Result<T>,
    ) -> Result<T> {
        let mut socket = self.take().await?;
        let result = run(&mut socket).await?;
        self.release(socket);
        Ok(result)
    }

    pub async fn take(&mut self) -> Result<Socket> {
        match self.idle.take() {
            Some(q) => Ok(q),
            None => Socket::open(self.port).await,
        }
    }

    pub fn release(&mut self, q: Socket) {
        self.idle = Some(q);
    }
}

impl Socket {
    /// CPU 0 is the AP on these Cortex-M machines. Read the fixed control
    /// registers without pausing the VM or attaching to the GDB stub.
    pub async fn cpu(&mut self) -> Result<crate::faults::CpuSample> {
        let [status, raw] = self
            .commands([
                ("query-status", json!({})),
                (
                    "human-monitor-command",
                    json!({"command-line": "info registers", "cpu-index": 0}),
                ),
            ])
            .await?;
        Ok(crate::faults::CpuSample {
            qmp: status["status"].as_str().context("QMP 状态无效")?.into(),
            registers: crate::faults::Registers::from_monitor(
                raw.as_str().context("QMP 寄存器响应无效")?,
            )?,
        })
    }

    pub async fn probe(&mut self, model: &crate::Model) -> Result<Probe> {
        if model.is_xring() {
            crate::xring::probe(self).await
        } else {
            self.bes_probe().await
        }
    }
    pub async fn open(port: u16) -> Result<Self> {
        let socket = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port)).await?;
        socket.set_nodelay(true)?;
        let (r, w) = socket.into_split();
        Self::init(r, w).await
    }
}

impl<R: AsyncRead + Unpin, W: AsyncWrite + Unpin> Monitor<R, W> {
    /// One live scatter read in ascending address order. Never fall back to
    /// physical reads on rejection, which could touch device registers.
    pub(crate) async fn read_ram(&mut self, ranges: &[Range<u32>]) -> Result<Vec<u8>> {
        ensure!(
            (1..=RAM_RANGES).contains(&ranges.len()),
            "QMP 内存范围数无效"
        );
        let mut bytes = 0;
        let mut end = 0;
        let mut list = Vec::with_capacity(ranges.len());
        for range in ranges {
            ensure!(
                range.start >= end && !range.is_empty() && range.len() <= RAM_BYTES - bytes,
                "QMP 内存范围无效"
            );
            bytes += range.len();
            end = range.end;
            list.push(json!({"addr": range.start, "size": range.len()}));
        }
        let reply = self.execute("x-query-ram", json!({"ranges":list})).await?;
        let data = STANDARD.decode(reply["data"].as_str().context("QMP 缺少内存数据")?)?;
        ensure!(data.len() == bytes, "QMP 返回的内存长度不符");
        Ok(data)
    }

    /// Both hardware families publish the scan flag on the controller.
    /// Query the CPU and radio in one write, independent of the display.
    pub(crate) async fn run_and_scan(&mut self) -> Result<(String, bool)> {
        let [status, scan] = self
            .commands([("query-status", json!({})), page_scan()])
            .await?;
        decode_run_and_scan(&status, &scan)
    }

    async fn bes_probe(&mut self) -> Result<Probe> {
        // In-band QMP commands execute in order. Submit the four reads in
        // one write so guest work between round trips cannot skew the probe.
        let lcd = "/machine/lcdc";
        let [status, panel, ms, scan] = self
            .commands([
                ("query-status", json!({})),
                ("qom-get", json!({"path":lcd,"property":"panel-visible"})),
                ("qom-get", json!({"path":lcd,"property":"last-frame-ms"})),
                page_scan(),
            ])
            .await?;
        let ms = ms.as_i64().context("last-frame-ms 无效")?;
        let (qmp, bt_page_scan) = decode_run_and_scan(&status, &scan)?;
        Ok(Probe {
            qmp,
            panel_visible: serde_json::from_value(panel)?,
            last_frame: if ms == 0 { None } else { Some(timestamp(ms)?) },
            bt_page_scan,
            xring: None,
            firmware_aod: None,
            slide_up: None,
        })
    }

    pub async fn key(&mut self, button: crate::Button, down: bool) -> Result<()> {
        let event = json!({
            "type": "key",
            "data": { "down": down, "key": { "type": "qcode", "data": button.qcode() } }
        });
        self.execute("input-send-event", json!({"events": [event]}))
            .await?;
        Ok(())
    }

    pub async fn wheel(&mut self, down: bool) -> Result<()> {
        let button = if down { "wheel-down" } else { "wheel-up" };
        let events = [true, false]
            .map(|pressed| json!({"type":"btn","data":{"button":button,"down":pressed}}));
        self.execute("input-send-event", json!({"events":events}))
            .await?;
        Ok(())
    }

    pub async fn input(
        &mut self,
        screen: [u16; 2],
        pos: Option<[u16; 2]>,
        pressed: Option<bool>,
    ) -> Result<()> {
        let mut events = Vec::new();
        if let Some(point) = pos {
            crate::input::validate_canvas(screen, point)?;
            for ((p, d), axis) in point.into_iter().zip(screen).zip(["x", "y"]) {
                let value = ((p as u32 * 2 + 1) * 16384) / d as u32;
                events.push(json!({"type":"abs","data":{"axis":axis,"value":value}}));
            }
        }
        if let Some(down) = pressed {
            events.push(json!({"type":"btn","data":{"button":"left","down":down}}));
        }
        self.execute("input-send-event", json!({"events": events}))
            .await?;
        Ok(())
    }
    pub async fn init(input: R, output: W) -> Result<Self> {
        let mut m = Self {
            lines: BufReader::new(input).lines(),
            output,
            request_id: 0,
            reason: None,
        };
        // A VNC client can connect while QEMU is opening this monitor.
        // Its notification may precede the greeting on the same socket.
        let greeting = m.next_non_event(true).await?;
        ensure!(
            greeting["QMP"].is_object() && !has_reply_fields(&greeting),
            "未收到 QMP greeting"
        );
        m.execute(CAPABILITIES, json!({})).await?;
        Ok(m)
    }

    async fn next_non_event(&mut self, negotiating: bool) -> Result<Value> {
        loop {
            let value = self.read().await?;
            let Some(event) = value.get("event") else {
                return Ok(value);
            };
            let event = event.as_str().context("QMP 事件名无效")?;
            ensure!(
                !event.is_empty() && value.get("QMP").is_none() && !has_reply_fields(&value),
                "QMP 事件格式无效"
            );
            ensure!(
                !negotiating || !matches!(event, "RESET" | "SHUTDOWN"),
                "QMP 握手期间收到 {event}"
            );
        }
    }
    async fn read(&mut self) -> Result<Value> {
        let line = self.lines.next_line().await?.ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "QMP 连接已关闭")
        })?;
        let value: Value = serde_json::from_str(&line)?;
        if value["event"] == "SHUTDOWN" {
            self.reason = value["data"]["reason"].as_str().map(str::to_owned);
        }
        Ok(value)
    }
    pub async fn execute(&mut self, command: &str, args: Value) -> Result<Value> {
        let [result] = self.commands([(command, args)]).await?;
        Ok(result)
    }

    pub(crate) async fn commands<const N: usize>(
        &mut self,
        requests: [(&str, Value); N],
    ) -> Result<[Value; N]> {
        let first = self.request_id + 1;
        let mut output = Vec::with_capacity(112 * N);
        for (command, args) in &requests {
            self.request_id += 1;
            serde_json::to_writer(
                &mut output,
                &json!({
                    "id": self.request_id, "execute": command, "arguments": args,
                }),
            )?;
            output.extend_from_slice(b"\r\n");
        }
        self.output.write_all(&output).await?;
        self.output.flush().await?;
        let mut replies = [const { Value::Null }; N];
        for (i, (command, _)) in requests.into_iter().enumerate() {
            replies[i] = self.reply(command, first + i as u64).await?;
        }
        Ok(replies)
    }

    async fn reply(&mut self, command: &str, id: u64) -> Result<Value> {
        // A cancelled movement can leave its acknowledgement in flight.
        // The following release must wait for its own result.
        loop {
            let mut value = self.next_non_event(command == CAPABILITIES).await?;
            if let Some(reply) = value["id"].as_u64() {
                if reply < id {
                    continue;
                }
                ensure!(reply == id, "{command}: QMP 响应序号不符");
            } else {
                bail!("{command}: QMP 响应缺少序号，{value}");
            }
            if let Some(v) = value.get_mut("return") {
                return Ok(v.take());
            }
            if let Some(e) = value.get("error") {
                let message = format!("{command}: {}", e["desc"]);
                if e["desc"].is_string() {
                    return Err(Rejected(message).into());
                }
                bail!(message);
            }
            bail!("{command}: QMP 响应没有结果");
        }
    }
    pub async fn events(mut self, mut on_reset: impl FnMut(&str)) -> Option<String> {
        while let Ok(event) = self.read().await {
            if event["event"] == "RESET" {
                on_reset(event["data"]["reason"].as_str().unwrap_or("unknown"));
            }
        }
        self.reason
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{DuplexStream, ReadHalf, WriteHalf, duplex, split};

    type Client = Monitor<ReadHalf<DuplexStream>, WriteHalf<DuplexStream>>;

    #[tokio::test]
    async fn notifications_before_greeting_do_not_consume_capabilities() -> Result<()> {
        let (local, mut peer) = duplex(4096);
        let (r, w) = split(local);
        for message in [
            json!({"event":"VNC_CONNECTED"}),
            json!({"event":"VNC_INITIALIZED"}),
            json!({"QMP":{}}),
            json!({"event":"VNC_DISCONNECTED"}),
            json!({"return":{}, "id":1}),
        ] {
            peer.write_all(format!("{message}\r\n").as_bytes()).await?;
        }
        drop(Monitor::init(r, w).await?);
        let mut input = BufReader::new(peer).lines();
        let command: Value = serde_json::from_str(&input.next_line().await?.unwrap())?;
        assert_eq!(command["execute"], "qmp_capabilities");
        assert_eq!(command["id"], 1);
        assert!(input.next_line().await?.is_none());
        Ok(())
    }

    #[tokio::test]
    async fn greeting_rejects_unexpected_replies_and_lifecycle_changes() -> Result<()> {
        for message in [
            json!({"event":"RESET"}),
            json!({"event":"SHUTDOWN"}),
            json!({"event":"VNC_CONNECTED","id":3,"return":{}}),
            json!({"return":{}, "id":0}),
            json!({"error":{}}),
            json!({"QMP":null}),
            json!({"QMP":{}, "id":1}),
            json!({"event":""}),
            json!({"event":null}),
            json!({"event":"VNC_CONNECTED","QMP":{}}),
        ] {
            let (local, mut peer) = duplex(4096);
            let (r, w) = split(local);
            peer.write_all(format!("{message}\r\n").as_bytes()).await?;
            peer.write_all(b"{\"QMP\":{}}\r\n{\"return\":{},\"id\":1}\r\n")
                .await?;
            peer.shutdown().await?;
            let error = Monitor::init(r, w).await.err().expect("invalid greeting");
            assert!(error.to_string().contains("QMP"));
            assert!(BufReader::new(peer).lines().next_line().await?.is_none());
        }
        Ok(())
    }

    #[tokio::test]
    async fn negotiation_does_not_cross_a_reset_or_shutdown() -> Result<()> {
        for event in ["RESET", "SHUTDOWN"] {
            let (local, mut peer) = duplex(4096);
            let (r, w) = split(local);
            for message in [
                json!({"QMP":{}}),
                json!({"event":event}),
                json!({"return":{}, "id":1}),
            ] {
                peer.write_all(format!("{message}\r\n").as_bytes()).await?;
            }
            peer.shutdown().await?;
            let error = Monitor::init(r, w).await.err().expect("interrupted");
            assert!(error.to_string().contains(event));
        }
        Ok(())
    }

    async fn pair() -> Result<(Client, BufReader<DuplexStream>)> {
        let (local, mut peer) = duplex(4096);
        peer.write_all(b"{\"QMP\":{}}\r\n{\"return\":{},\"id\":1}\r\n")
            .await?;
        let (r, w) = split(local);
        let client = Monitor::init(r, w).await?;
        let mut peer = BufReader::new(peer);
        let mut line = String::new();
        peer.read_line(&mut line).await?;
        let greeting: Value = serde_json::from_str(&line)?;
        assert_eq!(greeting["execute"], "qmp_capabilities");
        assert_eq!(greeting["id"], 1);
        Ok((client, peer))
    }

    #[tokio::test]
    async fn ram_reads_are_bounded_ordered_and_exact() -> Result<()> {
        let (mut client, mut peer) = pair().await?;
        for ranges in [
            vec![],
            vec![1..1, 2..4],
            vec![1..4, 2..3],
            vec![0..1, 1..(RAM_BYTES as u32 + 1)],
            (0..=RAM_RANGES as u32).map(|i| i..i + 1).collect(),
        ] {
            assert!(client.read_ram(&ranges).await.is_err());
        }
        let plan = [1..3, 7..8];
        for (id, data) in [(2, "YWJj"), (3, "YQ=="), (4, "YWJjZA=="), (5, "?")] {
            let reply = json!({"id":id, "return":{"data":data}});
            peer.write_all(format!("{reply}\r\n").as_bytes()).await?;
            let read = client.read_ram(&plan).await;
            if id == 2 {
                assert_eq!(read?, b"abc");
            } else {
                assert!(read.is_err());
            }
            let mut line = String::new();
            peer.read_line(&mut line).await?;
            assert_eq!(
                serde_json::from_str::<Value>(&line)?,
                json!({"id":id, "execute":"x-query-ram", "arguments":{
                    "ranges":[{"addr":1,"size":2},{"addr":7,"size":1}]
                }})
            );
        }
        Ok(())
    }

    #[tokio::test]
    async fn wheel_detent_sends_one_press_and_release() -> Result<()> {
        let (mut client, mut peer) = pair().await?;
        for (id, down, button) in [(2, true, "wheel-down"), (3, false, "wheel-up")] {
            peer.write_all(format!("{}\r\n", json!({"id":id, "return":{}})).as_bytes())
                .await?;
            client.wheel(down).await?;
            let mut line = String::new();
            peer.read_line(&mut line).await?;
            let msg: Value = serde_json::from_str(&line)?;
            assert_eq!(msg["execute"], "input-send-event");
            assert_eq!(
                msg["arguments"]["events"],
                json!([
                    {"type":"btn","data":{"button":button,"down":true}},
                    {"type":"btn","data":{"button":button,"down":false}}
                ])
            );
        }
        Ok(())
    }

    #[tokio::test]
    async fn reset_reasons_are_distinct_from_shutdown() -> Result<()> {
        let (client, mut peer) = pair().await?;
        for (event, reason) in [
            ("RESET", "guest-reset"),
            ("RESET", "host-qmp-system-reset"),
            ("SHUTDOWN", "host-qmp-quit"),
        ] {
            let message = json!({"event": event, "data": {"reason": reason}});
            peer.write_all(format!("{message}\r\n").as_bytes()).await?;
        }
        drop(peer);
        let mut resets = Vec::new();
        let exit = client
            .events(|reason| resets.push(reason.to_string()))
            .await;
        assert_eq!(exit.as_deref(), Some("host-qmp-quit"));
        assert_eq!(resets, ["guest-reset", "host-qmp-system-reset"]);
        Ok(())
    }

    #[tokio::test]
    async fn pipeline_submits_all_commands_before_reading_and_tracks_events() -> Result<()> {
        let (mut client, mut peer) = pair().await?;
        let server = async {
            let mut line = String::new();
            for (id, name) in [(2, "query-status"), (3, "qom-get")] {
                line.clear();
                peer.read_line(&mut line).await?;
                let msg: Value = serde_json::from_str(&line)?;
                assert_eq!(msg["id"], id);
                assert_eq!(msg["execute"], name);
                if name == "qom-get" {
                    assert_eq!(
                        msg["arguments"],
                        json!({"path":"/machine/btss","property":"page-scan"})
                    );
                }
            }
            peer.write_all(
                concat!(
                    "{\"id\":2,\"return\":{\"status\":\"running\"}}\r\n",
                    "{\"event\":\"SHUTDOWN\",\"data\":{\"reason\":\"host-qmp-quit\"}}\r\n",
                    "{\"id\":3,\"return\":true}\r\n"
                )
                .as_bytes(),
            )
            .await?;
            Ok::<_, anyhow::Error>(())
        };
        let query = client.run_and_scan();
        let ((status, scan), ()) = tokio::time::timeout(std::time::Duration::from_secs(2), async {
            tokio::try_join!(query, server)
        })
        .await??;
        assert_eq!(status, "running");
        assert!(scan);
        assert_eq!(client.reason.as_deref(), Some("host-qmp-quit"));
        Ok(())
    }

    #[test]
    fn run_and_scan_rejects_missing_or_untyped_state() {
        assert!(decode_run_and_scan(&json!({}), &json!(true)).is_err());
        assert!(decode_run_and_scan(&json!({"status":"running"}), &json!(0)).is_err());
        let (state, scan) =
            decode_run_and_scan(&json!({"status":"paused"}), &json!(false)).unwrap();
        assert_eq!(state, "paused");
        assert!(!scan);
    }

    #[tokio::test]
    async fn cancelled_move_cannot_acknowledge_release() -> Result<()> {
        let (mut client, mut peer) = pair().await?;
        let mut line = String::new();
        tokio::select! {
            _ = client.execute("move", json!({})) => panic!("no reply yet"),
            r = peer.read_line(&mut line) => { r?; }
        }
        assert_eq!(serde_json::from_str::<Value>(&line)?["id"], 2);
        peer.write_all(
            b"{\"id\":2,\"return\":{}}\r\n{\"id\":3,\"error\":{\"desc\":\"not released\"}}\r\n",
        )
        .await?;
        let err = client.execute("release", json!({})).await.unwrap_err();
        assert!(err.is::<Rejected>());
        assert_eq!(err.to_string(), r#"release: "not released""#);
        Ok(())
    }

    #[tokio::test]
    async fn rejects_wrong_ids_and_closed_connections() -> Result<()> {
        for reply in ["{\"return\":{}}", "{\"id\":3,\"return\":{}}"] {
            let (mut client, mut peer) = pair().await?;
            peer.write_all(format!("{reply}\r\n").as_bytes()).await?;
            let err = client.execute("query-status", json!({})).await.unwrap_err();
            assert!(err.to_string().contains("序号"));
            assert!(!err.is::<Rejected>());
        }
        let (mut client, mut peer) = pair().await?;
        peer.write_all(b"{\"id\":2,\"error\":{}}\r\n").await?;
        let err = client.execute("query-status", json!({})).await.unwrap_err();
        assert!(!err.is::<Rejected>());
        let (mut client, peer) = pair().await?;
        drop(peer);
        let err = client.execute("query-status", json!({})).await.unwrap_err();
        assert!(!err.is::<Rejected>());
        Ok(())
    }
}
