//! Bitta test to'plami ikkala bazada: TEST_DATABASE_URL berilmasa SQLite.
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use crm::{AppState, connect, migration::Migrator, payment, router, telegram};
use sea_orm::{ConnectionTrait, EntityTrait, PaginatorTrait};
use sea_orm_migration::MigratorTrait;
use serde_json::{Value, json};
use tower::ServiceExt;

async fn send(
    app: &Router,
    method: &str,
    uri: &str,
    secret: &str,
    body: Value,
) -> (StatusCode, Value) {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .header("x-telegram-bot-api-secret-token", secret)
        .body(Body::from(body.to_string()))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = to_bytes(res.into_body(), 1 << 20).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn works_the_same_on_both_databases() {
    let url = std::env::var("TEST_DATABASE_URL").unwrap_or_else(|_| {
        let file = std::env::temp_dir().join(format!("crm-test-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&file);
        format!("sqlite://{}?mode=rwc", file.display())
    });
    // Ikki mustaqil ulanish: deploydagi ikki backend.
    let (a, b) = (connect(&url).await.unwrap(), connect(&url).await.unwrap());
    Migrator::up(&a, None).await.unwrap();
    Migrator::up(&b, None).await.unwrap(); // takror ishga tushsa ham xato yo'q
    let apps = [a.clone(), b].map(|db| {
        router(AppState {
            db,
            webhook_secret: "sir".into(),
        })
    });

    assert_eq!(
        send(&apps[0], "GET", "/api/health/ready", "", Value::Null)
            .await
            .0,
        StatusCode::OK
    );

    // Bitta to'lov ikkala backendga 20 marta kelsa ham bitta yozuv.
    let pay = |key: &str, amount: i64, day: &str| json!({"amount": amount, "paid_on": day, "idempotency_key": key});
    let tasks: Vec<_> = (0..20)
        .map(|i| {
            let (app, body) = (
                apps[i % 2].clone(),
                pay("kalit-0001", 350_000, "2026-12-31"),
            );
            tokio::spawn(async move { send(&app, "POST", "/api/payments", "", body).await })
        })
        .collect();
    let mut ids = std::collections::HashSet::new();
    for t in tasks {
        let (status, body) = t.await.unwrap();
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["paid_on"], "2026-12-31");
        ids.insert(body["id"].as_i64().unwrap());
    }
    assert_eq!(ids.len(), 1);
    assert_eq!(payment::Entity::find().count(&a).await.unwrap(), 1);

    let post = |body| send(&apps[0], "POST", "/api/payments", "", body);
    assert_eq!(
        post(pay("kalit-0001", 1, "2026-12-31")).await.0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        post(pay("kalit-0002", 0, "2026-12-31")).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    // Bazaning o'zi ham manfiy summani qabul qilmaydi.
    assert!(a.execute_unprepared("INSERT INTO payment (amount, paid_on, idempotency_key, created_at) VALUES (-1, '2026-12-01', 'manfiy', '2026-12-01T00:00:00+00:00')").await.is_err());

    // Katta summa aniq qo'shiladi (float bo'lsa 1 so'm yo'qoladi), sana chegaralari kiradi.
    assert_eq!(
        post(pay("kalit-0003", 9_007_199_254_740_993, "2026-12-01"))
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        post(pay("kalit-0004", 5, "2027-01-01")).await.0,
        StatusCode::OK
    );
    let sum = async |q: &str| {
        send(
            &apps[1],
            "GET",
            &format!("/api/payments/summary?{q}"),
            "",
            Value::Null,
        )
        .await
        .1
    };
    assert_eq!(
        sum("from=2026-12-01&to=2026-12-31").await,
        json!({"total": 9_007_199_255_090_993_i64, "count": 2})
    );
    assert_eq!(
        sum("from=2025-01-01&to=2025-01-31").await,
        json!({"total": 0, "count": 0})
    );

    // Webhook: noto'g'ri sir rad etiladi, takror update bir marta yoziladi.
    let update = json!({"update_id": 7, "message": {"message_id": 1, "date": 1_797_900_000, "text": "/start",
        "chat": {"id": 5, "type": "private"}, "from": {"id": 5, "is_bot": false, "first_name": "Test"}}});
    let hook = async |i: usize, secret: &str| {
        send(
            &apps[i],
            "POST",
            "/api/telegram/webhook",
            secret,
            update.clone(),
        )
        .await
        .0
    };
    assert_eq!(hook(0, "xato").await, StatusCode::UNAUTHORIZED);
    assert_eq!(hook(0, "").await, StatusCode::UNAUTHORIZED);
    assert_eq!(hook(0, "sir").await, StatusCode::OK);
    assert_eq!(hook(1, "sir").await, StatusCode::OK);
    assert_eq!(telegram::Entity::find().count(&a).await.unwrap(), 1);
}
