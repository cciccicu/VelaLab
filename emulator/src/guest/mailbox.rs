//! The supervisor owns the only QEMU Guest Tools connection for this run.
//! Local clients get a fair turn for a group of VLT2 exchanges. Closing the
//! management stream releases the turn, including on client cancellation.
use super::{
    LinkError,
    wire::{CAPACITY, HEADER},
};
use crate::{
    OperationError,
    protocol::{self, Channel, LOCAL},
};
use anyhow::{Context, Result, ensure};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    sync::{Mutex, MutexGuard},
};

// Local only. A VLT2 request always includes at least a full header.
pub(super) const YIELD: u32 = 0;

pub(crate) struct Mailbox {
    port: u16,
    socket: Mutex<Option<TcpStream>>,
}

impl Mailbox {
    pub(crate) fn new(port: u16) -> Self {
        Self {
            port,
            socket: Mutex::new(None),
        }
    }

    async fn acquire(&self, io: &mut Channel) -> Result<MutexGuard<'_, Option<TcpStream>>> {
        // A queued client sends nothing until it owns the channel.
        let mut slot = tokio::select! {
            biased;
            _ = io.fill_buf() => anyhow::bail!("等待 Guest Tools 的客户端已断开"),
            slot = self.socket.lock() => slot,
        };
        if slot.is_none() {
            let socket = TcpStream::connect((LOCAL, self.port))
                .await
                .context(LinkError::Connect)?;
            socket.set_nodelay(true)?;
            *slot = Some(socket);
        }
        protocol::send(io, Ok::<_, OperationError>(())).await?;
        Ok(slot)
    }

    pub(crate) async fn serve(&self, io: &mut Channel) -> Result<()> {
        let mut slot = self.acquire(io).await?;
        let mut frame = vec![0; CAPACITY];
        while !io.fill_buf().await?.is_empty() {
            let size = io.read_u32_le().await?;
            if size == YIELD {
                drop(slot);
                slot = self.acquire(io).await?;
                continue;
            }
            frame[..4].copy_from_slice(&size.to_le_bytes());
            let size = size as usize;
            ensure!((HEADER..=CAPACITY).contains(&size), LinkError::Protocol);
            io.read_exact(&mut frame[4..size]).await?;

            // Never return a partially consumed stream to another caller.
            // If the client disappears during an exchange, discard the
            // connection without replaying the request.
            let mut socket = slot.take().context(LinkError::Disconnected)?;
            let len = tokio::select! {
                biased;
                _ = io.fill_buf() => return Ok(()),
                result = async {
                    socket.write_all(&frame[..size]).await?;
                    let len = socket.read_u32_le().await?;
                    frame[..4].copy_from_slice(&len.to_le_bytes());
                    let len = len as usize;
                    // QEMU replies with just the length when the device is busy.
                    ensure!(len == 4 || (HEADER..=CAPACITY).contains(&len), LinkError::Protocol);
                    socket.read_exact(&mut frame[4..len]).await?;
                    Ok::<_, anyhow::Error>(len)
                } => result?,
            };
            *slot = Some(socket);
            io.get_mut().write_all(&frame[..len]).await?;
        }
        Ok(())
    }
}
