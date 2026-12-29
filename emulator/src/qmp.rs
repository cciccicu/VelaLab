//! Each monitor has one owner, so event notifications never consume a reply.
use crate::{Probe, timestamp};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader, Lines};
use tokio::net::{
    TcpStream,
    tcp::{OwnedReadHalf, OwnedWriteHalf},
};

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
    async fn bes_probe(&mut self) -> Result<Probe> {
        // In-band QMP commands execute in order. Submit the four reads in
        // one write so guest work between round trips cannot skew the probe.
        let lcd = "/machine/lcdc";
        let [status, panel, ms, scan] = self
            .commands([
                ("query-status", json!({})),
                ("qom-get", json!({"path":lcd,"property":"panel-visible"})),
                ("qom-get", json!({"path":lcd,"property":"last-frame-ms"})),
                (
                    "qom-get",
                    json!({"path":"/machine/btss","property":"page-scan"}),
                ),
            ])
            .await?;
        let ms = ms.as_i64().context("last-frame-ms 无效")?;
        Ok(Probe {
            qmp: status["status"]
                .as_str()
                .context("QMP 状态无效")?
                .to_owned(),
            panel_visible: serde_json::from_value(panel)?,
            last_frame: if ms == 0 { None } else { Some(timestamp(ms)?) },
            bt_page_scan: serde_json::from_value(scan)?,
            xring: None,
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
        ensure!(m.read().await?.get("QMP").is_some(), "未收到 QMP greeting");
        m.execute("qmp_capabilities", json!({})).await?;
        Ok(m)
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
            let mut value = self.read().await?;
            if value.get("event").is_some() {
                continue;
            }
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
                bail!("{command}: {}", e["desc"]);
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
        let query = client.commands([("query-status", json!({})), ("qom-get", json!({}))]);
        let ([status, panel], ()) =
            tokio::time::timeout(std::time::Duration::from_secs(2), async {
                tokio::try_join!(query, server)
            })
            .await??;
        assert_eq!(status["status"], "running");
        assert_eq!(panel, true);
        assert_eq!(client.reason.as_deref(), Some("host-qmp-quit"));
        Ok(())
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
        assert!(err.to_string().contains("not released"));
        Ok(())
    }

    #[tokio::test]
    async fn rejects_wrong_ids_and_closed_connections() -> Result<()> {
        for reply in ["{\"return\":{}}", "{\"id\":3,\"return\":{}}"] {
            let (mut client, mut peer) = pair().await?;
            peer.write_all(format!("{reply}\r\n").as_bytes()).await?;
            let err = client.execute("query-status", json!({})).await.unwrap_err();
            assert!(err.to_string().contains("序号"));
        }
        let (mut client, peer) = pair().await?;
        drop(peer);
        assert!(client.execute("query-status", json!({})).await.is_err());
        Ok(())
    }
}
