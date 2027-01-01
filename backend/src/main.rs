use axum::{Router, http::StatusCode, routing::any};
use std::sync::Arc;

use crm::{AppState, bot::Bot, connect, migration::Migrator, router};
use sea_orm_migration::MigratorTrait;
use tower_http::services::{ServeDir, ServeFile};

type Error = Box<dyn std::error::Error>;

#[tokio::main]
async fn main() -> Result<(), Error> {
    tracing_subscriber::fmt().init();
    match std::env::args().nth(1).as_deref() {
        Some("api") => api().await,
        Some("migrate") => Ok(Migrator::up(&connect(&env("DATABASE_URL")?).await?, None).await?),
        Some("owner") => owner().await,
        Some("openapi") => {
            println!("{}", crm::openapi().to_pretty_json()?);
            Ok(())
        }
        _ => Err("foydalanish: crm api | migrate | openapi | owner <ism> <telefon>".into()),
    }
}

fn env(name: &str) -> Result<String, Error> {
    std::env::var(name)
        .ok()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| format!("{name} berilmagan").into())
}

/// Token va guruh ixtiyoriy: kiritilmasa, hammasi ishlaydi, faqat guruhga hech narsa bormaydi.
fn bot() -> Result<Option<Arc<Bot>>, Error> {
    let Ok(token) = env("TELEGRAM_BOT_TOKEN") else {
        return Ok(None);
    };
    let group = match env("TELEGRAM_GROUP_ID") {
        Ok(id) => Some(
            id.parse()
                .map_err(|_| "TELEGRAM_GROUP_ID raqam bo'lsin, masalan -1001234567890")?,
        ),
        Err(_) => None,
    };
    let api = env("TELEGRAM_API").unwrap_or_else(|_| "https://api.telegram.org".into());
    let mut bot = Bot::new(&api, &token, group)?;
    bot.site = env("SITE_URL").ok();
    Ok(Some(Arc::new(bot)))
}

/// Sayt bilan umumiy kalit, ixtiyoriy. Kiritish: scripts/sayt.sh
/// Telegram so'rovini soxtasidan shu kalit ajratadi: topib bo'lmaydigan uzunlikda bo'lsin.
fn webhook_secret() -> Result<Arc<str>, Error> {
    let key = env("TELEGRAM_WEBHOOK_SECRET")?;
    if key.len() < 24 {
        return Err("TELEGRAM_WEBHOOK_SECRET kamida 24 belgi bo'lsin".into());
    }
    Ok(key.into())
}
fn site_key() -> Result<Option<Arc<str>>, Error> {
    match env("SITE_KEY") {
        Ok(key) if key.len() < 32 => Err("SITE_KEY kamida 32 belgi bo'lsin".into()),
        key => Ok(key.ok().map(Into::into)),
    }
}

async fn api() -> Result<(), Error> {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let at = info.location().map(ToString::to_string);
        crm::bot::trouble(format!("Dastur to'xtab qoldi: {}", at.unwrap_or_default()));
        before(info);
    }));
    let state = AppState {
        db: connect(&env("DATABASE_URL")?).await?,
        webhook_secret: webhook_secret()?,
        behind_proxy: std::env::var("BEHIND_PROXY").is_ok_and(|v| v == "1"),
        bot: bot()?,
        site_key: site_key()?,
    };
    tokio::spawn(crm::money::run(state.db.clone()));
    if let Some(bot) = state.bot.clone() {
        tokio::spawn(crm::bot::run(state.db.clone(), bot.clone()));
        let secret = state.webhook_secret.clone();
        tokio::spawn(crm::notice::run(state.db.clone(), bot, secret));
    }
    let addr = std::env::var("LISTEN").unwrap_or_else(|_| "127.0.0.1:8080".into());
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("{addr} da ishlayapti");
    // Deploy paytida eski nusxa boshlangan so'rovlarini tugatib o'chadi.
    let mut app = router(state);
    if let Ok(dir) = std::env::var("WEB_DIR") {
        app = with_web(app, &dir);
    }
    let app = app.into_make_service_with_connect_info::<std::net::SocketAddr>();
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

/// Sayt fayllari API bilan bitta image'da: ikkalasi doim bir versiyada bo'ladi.
fn with_web(app: Router, dir: &str) -> Router {
    let page = ServeFile::new(format!("{dir}/index.html"));
    // Yo'q API manzili va eski fayl 404 qaytaradi, sahifani emas.
    app.route("/api/{*rest}", any(|| async { StatusCode::NOT_FOUND }))
        .nest_service("/assets", ServeDir::new(format!("{dir}/assets")))
        .fallback_service(ServeDir::new(dir).fallback(page))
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

/// Birinchi rahbarni ochadi yoki parolini yangilaydi. Parol stdin'dan: buyruqlar tarixida qolmaydi.
async fn owner() -> Result<(), Error> {
    let args: Vec<String> = std::env::args().skip(2).collect();
    let [name, phone] = args.as_slice() else {
        return Err("foydalanish: crm owner <ism> <telefon>, parol stdin'dan".into());
    };
    let mut password = String::new();
    std::io::stdin().read_line(&mut password)?;
    let db = connect(&env("DATABASE_URL")?).await?;
    crm::staff::rescue_owner(&db, name, phone, password.trim_end().into())
        .await
        .map_err(|e| format!("{e:?}"))?;
    println!("Tayyor: {name}");
    Ok(())
}
