use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::Arc;

use clap::Parser;
use data_storer::app::{AppState, build_router};
use data_storer::storage::Storage;

#[derive(Parser)]
#[command(version = data_storer::api::VERSION, about = "Stores uploaded HTML reports per project and serves them")]
struct Args {
    #[arg(long, default_value = "0.0.0.0:8787")]
    listen: SocketAddr,
    #[arg(long, default_value = "data")]
    data_dir: PathBuf,
    #[arg(long, default_value_t = 500)]
    max_upload_mb: u64,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    handsome_logger::init_without_local_time()?;
    let args = Args::parse();
    let storage = Storage::open(args.data_dir.clone()).await?;
    let migrated = data_storer::migrate::migrate(&storage).await?;
    if !migrated.is_empty() {
        log::info!(
            "migrated {} uploads of the original format into snapshots",
            migrated.len()
        );
    }
    let state = AppState {
        storage: Arc::new(storage),
        max_upload_bytes: args.max_upload_mb * 1024 * 1024,
    };
    let listener = tokio::net::TcpListener::bind(args.listen).await?;
    let urls: Vec<String> = reachable_addresses(listener.local_addr()?)
        .iter()
        .map(|address| format!("http://{address}/"))
        .collect();
    log::info!(
        "listening on {}, data dir {}",
        urls.join(" and "),
        args.data_dir.display()
    );
    axum::serve(
        listener,
        build_router(state).into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}

// An unspecified address is reachable as localhost and as the LAN address of the default route.
fn reachable_addresses(listening: SocketAddr) -> Vec<SocketAddr> {
    if !listening.ip().is_unspecified() {
        return vec![listening];
    }
    let mut addresses = vec![SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), listening.port())];
    let lan_ip = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        .and_then(|socket| socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).map(|()| socket))
        .and_then(|socket| socket.local_addr())
        .map(|address| address.ip());
    if let Ok(ip) = lan_ip
        && !ip.is_unspecified()
    {
        addresses.push(SocketAddr::new(ip, listening.port()));
    }
    addresses
}
