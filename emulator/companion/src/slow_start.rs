//! A slow local controller must not block unrelated supervisor work.
//! The radio operation still owns initialization until the HCI bridge opens.
use super::*;
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::mpsc,
    thread,
};
use tokio::sync::oneshot;

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn slow_hci_open_allows_a_reset_before_connect() -> Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let radio = test_radio(listener.local_addr()?.port(), State::Disconnected);
    let changes = radio.state.subscribe();
    let (first, waiting) = oneshot::channel();
    let (interrupt, reset) = oneshot::channel();
    let (release, proceed) = mpsc::channel();
    let server = thread::spawn(move || -> Result<()> {
        let (mut io, _) = listener.accept()?;
        io.set_read_timeout(Some(Duration::from_secs(3)))?;
        let mut first = Some(first);
        loop {
            let mut frame = [0; 4];
            io.read_exact(&mut frame)?;
            let [kind, lo, hi, n] = frame;
            ensure!(kind == 1, "expected HCI command");
            let opcode = u16::from_le_bytes([lo, hi]);
            io.read_exact(&mut [0; 255][..n as usize])?;
            if let Some(signal) = first.take() {
                ensure!(opcode == 0x0c03, "expected HCI Reset");
                signal.send(()).unwrap();
                proceed
                    .recv_timeout(Duration::from_secs(2))
                    .context("supervisor stalled during controller initialization")?;
            }
            // HCI Command Complete. The virtual bridge already has defaults
            // for the optional address and buffer size.
            io.write_all(&[4, 0x0e, 4, 1, lo, hi, 0])?;
            if opcode == 0x200c {
                break; // LE scan enabled, initialization complete.
            }
        }
        ensure!(
            io.read(&mut [0])? == 0,
            "unexpected HCI traffic after reset"
        );
        Ok(())
    });
    // Run both tasks on the sole scheduler worker, separate from the
    // test entry point. The controller will not answer until this runs.
    let supervisor = tokio::spawn(async move {
        waiting.await.unwrap();
        let _ = interrupt.send(());
        let _ = release.send(());
    });
    let opening = tokio::spawn(async move {
        let result = radio
            .run_after(Operation::Connect, std::future::ready(Ok(())), async {
                reset.await.unwrap();
                anyhow!("test reset")
            })
            .await;
        (radio, result)
    });
    let (radio, result) = opening.await?;
    supervisor.await?;
    server.join().unwrap()?;
    assert_eq!(result.unwrap_err().to_string(), "test reset");
    assert!(!changes.has_changed()?);
    assert!(radio.link.try_lock()?.is_none());
    Ok(())
}

#[tokio::test]
async fn hci_rejection_is_reported_on_a_current_thread_runtime() -> Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let radio = test_radio(listener.local_addr()?.port(), State::Disconnected);
    let server = thread::spawn(move || -> Result<()> {
        let (mut io, _) = listener.accept()?;
        io.set_read_timeout(Some(Duration::from_secs(3)))?;
        let mut command = [0; 4];
        io.read_exact(&mut command)?;
        ensure!(command == [1, 3, 0x0c, 0], "expected HCI Reset");
        io.write_all(&[4, 0x0e, 4, 1, 3, 0x0c, 0x0c])?;
        Ok(())
    });
    let err = radio.run(Operation::Connect).await.unwrap_err();
    server.join().unwrap()?;
    assert!(
        err.to_string()
            .contains("HCI command 0x0c03 failed: status 0x0c")
    );
    assert_eq!(radio.state(), State::Disconnected);
    Ok(())
}
