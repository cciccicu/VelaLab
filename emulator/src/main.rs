use clap::Parser;
use velalab_emulator::local_host;

#[derive(Parser)]
#[command(version, about = "VelaLab 实例管理进程，由启动设备的操作自动创建")]
struct Worker {
    instance: String,
    instance_id: uuid::Uuid,
    session: String,
    #[arg(long)]
    debug: bool,
}

#[tokio::main(worker_threads = 2)]
async fn main() -> anyhow::Result<()> {
    let worker = Worker::parse();
    local_host()?
        .run_worker(
            &worker.instance,
            worker.instance_id,
            &worker.session,
            worker.debug,
        )
        .await
}
