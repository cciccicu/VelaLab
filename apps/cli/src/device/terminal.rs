use anyhow::Result;
use emulator::Session;
use std::io::Write;

pub async fn shell(d: &Session, command: Option<String>) -> Result<()> {
    if let Some(command) = command {
        let output = d.shell(&command).await?;
        let mut stdout = std::io::stdout();
        stdout.write_all(&output)?;
        stdout.flush()?;
        return Ok(());
    }
    let mut term = d.terminal_as("CLI 终端（velalab）").await?;
    let result = interact(&mut term).await;
    // A broken output pipe or unreadable stdin must not keep the firmware
    // terminal busy until its idle lease runs out.
    if result.is_err() {
        let _ = tokio::time::timeout(std::time::Duration::from_secs(3), term.close()).await;
    }
    result
}

async fn interact(term: &mut emulator::guest::GuestTerminal) -> Result<()> {
    use std::{
        io::{self, BufRead},
        sync::mpsc,
        time::Duration,
    };
    let mut stdout = io::stdout();
    // Keep draining the device while a line editor owns stdin. A
    // detached reader won't keep the CLI alive after remote EOF.
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            if tx.send(line).is_err() {
                return;
            }
        }
        let _ = tx.send(Ok("exit".into()));
    });
    let mut pending = Vec::new();
    let mut delay = 10;
    loop {
        if pending.is_empty()
            && let Ok(line) = rx.try_recv()
        {
            pending = line?.into_bytes();
            pending.push(b'\n');
        }
        let frame = term.step(&pending).await?;
        pending.drain(..frame.written);
        if !frame.output.is_empty() {
            stdout.write_all(&frame.output)?;
            stdout.flush()?;
        }
        if frame.closed {
            return Ok(());
        }
        if frame.written == 0 && frame.output.is_empty() {
            tokio::time::sleep(Duration::from_millis(delay)).await;
            delay = (delay * 2).min(250);
        } else {
            delay = 10;
        }
    }
}
