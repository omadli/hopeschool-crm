use crm::{AppState, connect, migration::Migrator, router};
use sea_orm_migration::MigratorTrait;

type Error = Box<dyn std::error::Error>;

#[tokio::main]
async fn main() -> Result<(), Error> {
    tracing_subscriber::fmt().init();
    match std::env::args().nth(1).as_deref() {
        Some("api") => api().await,
        Some("migrate") => Ok(Migrator::up(&connect(&env("DATABASE_URL")?).await?, None).await?),
        Some("openapi") => {
            println!("{}", crm::openapi().to_pretty_json()?);
            Ok(())
        }
        _ => Err("foydalanish: crm api | migrate | openapi".into()),
    }
}

fn env(name: &str) -> Result<String, Error> {
    std::env::var(name)
        .ok()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| format!("{name} berilmagan").into())
}

async fn api() -> Result<(), Error> {
    let state = AppState {
        db: connect(&env("DATABASE_URL")?).await?,
        webhook_secret: env("TELEGRAM_WEBHOOK_SECRET")?.into(),
    };
    let addr = std::env::var("LISTEN").unwrap_or_else(|_| "127.0.0.1:8080".into());
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("{addr} da ishlayapti");
    // Deploy paytida eski nusxa boshlangan so'rovlarini tugatib o'chadi.
    axum::serve(listener, router(state))
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

async fn shutdown() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = signal(SignalKind::terminate()).expect("SIGTERM");
        tokio::select! { _ = term.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}
