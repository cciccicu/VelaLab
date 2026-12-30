use velalab_emulator::Host;

#[tokio::main(worker_threads = 2)]
async fn main() -> anyhow::Result<()> {
    Host::run_worker().await
}
