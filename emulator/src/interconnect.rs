//! Built-in companion messages and exclusive transfer of the current session to AstroBox.
use crate::{
    ErrorCode, OperationError, Session,
    protocol::{self, Channel, Request},
};
use anyhow::{Result, bail, ensure};
use companion::{Operation, Outcome, Radio};
use tokio::io::{AsyncBufReadExt, Lines};

pub use companion::interconnect::{Batch, Cursor, Direction, Message, Payload, PeerState};

impl Session {
    /// Opens the OS URL handler. This does not confirm an AstroBox connection.
    pub async fn open_astrobox(&self) -> Result<()> {
        let Outcome::AstroBoxOpened = self.radio(Operation::OpenAstroBox).await? else {
            bail!("AstroBox 接管响应无效");
        };
        Ok(())
    }

    /// Call after disconnecting the external peer.
    pub async fn resume_companion(&self) -> Result<()> {
        let Outcome::Connection { connected: true } = self.radio(Operation::Connect).await? else {
            bail!("内置伴侣未连接");
        };
        Ok(())
    }

    /// Advertise the simulated phone application's state for this link only.
    pub async fn set_interconnect_peer(&self, package: &str, state: PeerState) -> Result<()> {
        let op = Operation::SetPeer {
            package: package.to_owned(),
            state,
        };
        let Outcome::PeerStateQueued = self.radio(op).await? else {
            bail!("Interconnect 手机端状态响应无效");
        };
        Ok(())
    }

    /// Returns the local history id of the queued message, not a device acknowledgement.
    pub async fn send_interconnect(&self, package: &str, data: Vec<u8>) -> Result<u64> {
        let op = Operation::SendMessage {
            package: package.to_owned(),
            data,
        };
        let Outcome::MessageQueued { id } = self.radio(op).await? else {
            bail!("Interconnect 发送响应无效");
        };
        Ok(id)
    }

    async fn message_stream(
        &self,
        package: Option<&str>,
        cursor: Option<&Cursor>,
        follow: bool,
    ) -> Result<Stream> {
        if let Some(cursor) = cursor {
            ensure!(
                cursor.session == self.id(),
                ErrorCode::SessionChanged.with_message("消息游标属于另一次运行，请重新读取消息")
            );
        }
        let request = Request::Interconnect {
            package: package.map(str::to_owned),
            after: cursor.map_or(0, |c| c.after),
            follow,
        };
        let io = protocol::open(&self.active()?, request).await?;
        Ok(Stream { lines: io.lines() })
    }

    /// Pass None on the first read and the returned batch's cursor on subsequent calls.
    pub async fn interconnect_messages(
        &self,
        package: Option<&str>,
        cursor: Option<&Cursor>,
    ) -> Result<Batch> {
        self.message_stream(package, cursor, false)
            .await?
            .recv()
            .await
    }

    /// The first batch includes retained history. Dropping the stream stops the subscription.
    pub async fn subscribe_interconnect(
        &self,
        package: Option<&str>,
        cursor: Option<&Cursor>,
    ) -> Result<Stream> {
        self.message_stream(package, cursor, true).await
    }
}

pub struct Stream {
    lines: Lines<Channel>,
}

impl Stream {
    /// Cancelling this call in select! keeps partial messages for the next read.
    pub async fn recv(&mut self) -> Result<Batch> {
        protocol::next_response(&mut self.lines).await
    }
}

pub(crate) async fn serve(
    io: &mut Channel,
    radio: &Radio,
    session: &str,
    package: Option<&str>,
    mut after: u64,
    follow: bool,
) -> Result<()> {
    let mut history = radio.messages();
    let mut first = true;
    loop {
        let batch = history.borrow_and_update().read(session, package, after);
        ensure!(
            after <= batch.cursor.after,
            ErrorCode::InvalidArgument.with_message("消息游标超过本次运行的最新序号")
        );
        after = batch.cursor.after;
        if first || !batch.messages.is_empty() || batch.missed > 0 {
            protocol::send(io, Ok::<_, OperationError>(batch)).await?;
            first = false;
        }
        if !follow {
            return Ok(());
        }
        tokio::select! {
            _ = io.fill_buf() => return Ok(()),
            change = history.changed() => change?,
        }
    }
}
