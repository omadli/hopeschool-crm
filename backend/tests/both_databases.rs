//! Bitta test to'plami ikkala bazada: TEST_DATABASE_URL berilmasa SQLite.
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use crm::{AppState, connect, entity::account, migration::Migrator, router, staff, telegram};
use sea_orm::{ConnectionTrait, DatabaseConnection, EntityTrait, PaginatorTrait};
use sea_orm_migration::MigratorTrait;
use serde_json::{Value, json};
use tower::ServiceExt;

const OK: StatusCode = StatusCode::OK;
const PASSWORD: &str = "juda-maxfiy-1";

/// Bitta brauzer: cookie'sini o'zi eslab qoladi.
#[derive(Clone)]
struct Browser {
    app: Router,
    cookie: String,
    ip: &'static str,
}
impl Browser {
    fn new(app: &Router, ip: &'static str) -> Self {
        let (app, cookie) = (app.clone(), String::new());
        Self { app, cookie, ip }
    }
    async fn send(&mut self, method: &str, uri: &str, body: Value) -> (StatusCode, Value) {
        self.send_from("same-origin", method, uri, body).await
    }
    async fn send_from(
        &mut self,
        site: &str,
        method: &str,
        uri: &str,
        body: Value,
    ) -> (StatusCode, Value) {
        let req = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .header("sec-fetch-site", site)
            .header("cookie", format!("boshqa=1; {}", self.cookie))
            .header("x-real-ip", self.ip)
            .header("x-telegram-bot-api-secret-token", site)
            .body(Body::from(body.to_string()))
            .unwrap();
        let res = self.app.clone().oneshot(req).await.unwrap();
        if let Some(set) = res.headers().get("set-cookie") {
            let set = set.to_str().unwrap();
            assert!(set.starts_with("__Host-sid="), "{set}");
            assert!(
                ["HttpOnly", "Secure", "SameSite=Lax", "Path=/"]
                    .iter()
                    .all(|x| set.contains(x)),
                "{set}"
            );
            self.cookie = set.split(';').next().unwrap().to_owned();
        }
        let status = res.status();
        let bytes = to_bytes(res.into_body(), 1 << 20).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }
    async fn get(&mut self, uri: &str) -> (StatusCode, Value) {
        self.send("GET", uri, Value::Null).await
    }
    async fn login(&mut self, phone: &str, password: &str) -> StatusCode {
        let body = json!({"phone": phone, "password": password, "device": "HS-1"});
        self.send("POST", "/api/login", body).await.0
    }
}

async fn start() -> (DatabaseConnection, [Router; 2]) {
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
            behind_proxy: true,
        })
    });
    (a, apps)
}

#[tokio::test(flavor = "multi_thread")]
async fn works_the_same_on_both_databases() {
    let (db, apps) = start().await;
    closed_by_default(&apps[0]).await;
    staff::rescue_owner(&db, "Rahbar", "+998 90 000 00 01", PASSWORD.into())
        .await
        .unwrap();
    let mut owner = Browser::new(&apps[0], "10.0.0.1");
    sessions(&apps, &mut owner).await;
    let clerk = staff_and_roles(&apps, &mut owner).await;
    settings(&mut owner, &clerk).await;
    history(&db, &mut owner, &clerk).await;
    limits(&db, &apps).await;
    webhook(&db, &apps).await;
}

/// Ochiq ro'yxatda yo'q har bir manzil kirmagan odamga yopiq.
async fn closed_by_default(app: &Router) {
    let open = [
        ("get", "/api/health/ready"),
        ("get", "/api/center"),
        ("post", "/api/login"),
    ];
    let api = serde_json::to_value(crm::openapi()).unwrap();
    let mut closed = 0;
    for (path, item) in api["paths"].as_object().unwrap() {
        for method in item.as_object().unwrap().keys() {
            if open.contains(&(method, path)) {
                continue;
            }
            let uri = path.replace("{id}", "1");
            for cookie in ["", "__Host-sid=yolgon"] {
                let mut guest = Browser::new(app, "10.0.0.9");
                guest.cookie = cookie.into();
                let got = guest.send(&method.to_uppercase(), &uri, json!({})).await.0;
                assert_eq!(got, StatusCode::UNAUTHORIZED, "{method} {path}");
            }
            closed += 1;
        }
    }
    assert!(closed > 20, "{closed}");
    let mut guest = Browser::new(app, "10.0.0.9");
    assert_eq!(guest.get("/api/health/ready").await.0, OK);
    assert_eq!(guest.get("/api/center").await.1["name"], "Hope School");
}

async fn sessions(apps: &[Router; 2], owner: &mut Browser) {
    assert_eq!(
        owner.login("900000001", "xato-parol").await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        owner.login("90000", PASSWORD).await,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(owner.login("+998 90 000-00-01", PASSWORD).await, OK);
    let (status, me) = owner.get("/api/me").await;
    assert_eq!(
        (status, &me["name"], &me["owner"], &me["must_change"]),
        (OK, &json!("Rahbar"), &json!(true), &json!(false))
    );

    // Sessiya bazada: ikkinchi backend ham taniydi.
    let mut second = Browser::new(&apps[1], "10.0.0.2");
    second.cookie = owner.cookie.clone();
    assert_eq!(second.get("/api/me").await.0, OK);
    assert_eq!(second.login("900000001", PASSWORD).await, OK);
    let (_, open) = owner.get("/api/me/sessions").await;
    let open = open.as_array().unwrap();
    assert_eq!(open.len(), 2);
    assert_eq!(open.iter().filter(|s| s["current"] == true).count(), 1);

    // Boshqa sayt so'rovi o'tmaydi, o'qish esa zararsiz.
    let end = "/api/me/sessions/end-others";
    for site in ["cross-site", "same-site", "none"] {
        let got = owner.send_from(site, "POST", end, json!({})).await.0;
        assert_eq!(got, StatusCode::FORBIDDEN, "{site}");
    }
    assert_eq!(second.get("/api/me").await.0, OK);
    assert_eq!(owner.send("POST", end, json!({})).await.0, OK);
    assert_eq!(second.get("/api/me").await.0, StatusCode::UNAUTHORIZED);

    // Chiqqandan keyin eski cookie ishlamaydi.
    assert_eq!(second.login("900000001", PASSWORD).await, OK);
    let stolen = second.clone();
    assert_eq!(second.send("POST", "/api/logout", json!({})).await.0, OK);
    second.cookie = stolen.cookie;
    assert_eq!(second.get("/api/me").await.0, StatusCode::UNAUTHORIZED);
}

async fn staff_and_roles(apps: &[Router; 2], owner: &mut Browser) -> Browser {
    let (_, roles) = owner.get("/api/roles").await;
    let id = |name: &str| {
        let all = roles.as_array().unwrap();
        all.iter().find(|r| r["name"] == name).unwrap()["id"].clone()
    };
    let (boss, clerk_role) = (id("Rahbar"), id("Qabul xodimi"));
    let form = |name: &str, phone: &str, role: &Value| json!({"name": name, "phone": phone, "role_id": role, "branch_id": null, "password": "vaqtincha-1"});
    let (status, clerk_id) = owner
        .send(
            "POST",
            "/api/staff",
            form("Kamola", "900000002", &clerk_role),
        )
        .await;
    assert_eq!(status, OK, "{clerk_id}");
    for (body, want) in [
        (
            form("Boshqa", "900000002", &clerk_role),
            StatusCode::CONFLICT,
        ),
        (
            form(" ", "900000003", &clerk_role),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            form("A", "900000003", &json!(999)),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ] {
        assert_eq!(owner.send("POST", "/api/staff", body).await.0, want);
    }

    // Vaqtinchalik parol: almashtirmaguncha boshqa hech narsa ochilmaydi.
    let mut clerk = Browser::new(&apps[1], "10.0.0.3");
    assert_eq!(clerk.login("900000002", "vaqtincha-1").await, OK);
    assert_eq!(clerk.get("/api/branches").await.0, StatusCode::FORBIDDEN);
    let change = |old: &str, new: &str| json!({"old": old, "new": new});
    for (old, new) in [
        ("xato", PASSWORD),
        ("vaqtincha-1", "qisqa"),
        ("vaqtincha-1", "vaqtincha-1"),
    ] {
        let got = clerk
            .send("POST", "/api/me/password", change(old, new))
            .await;
        assert_eq!(got.0, StatusCode::UNPROCESSABLE_ENTITY, "{old} {new}");
    }
    let body = change("vaqtincha-1", PASSWORD);
    assert_eq!(clerk.send("POST", "/api/me/password", body).await.0, OK);
    assert_eq!(clerk.get("/api/branches").await.0, OK);

    // Qabul xodimiga rahbarning hamma manzili yopiq.
    let staff_uri = format!("/api/staff/{clerk_id}");
    for (method, uri) in [
        ("GET", "/api/staff"),
        ("POST", "/api/staff"),
        ("PUT", &staff_uri),
        ("POST", &format!("{staff_uri}/archive")),
        ("GET", "/api/roles"),
        ("POST", "/api/roles"),
        ("PUT", "/api/roles/3"),
        ("POST", "/api/roles/3/archive"),
        ("GET", "/api/audit"),
        ("GET", "/api/logins"),
        ("PUT", "/api/center"),
        ("POST", "/api/branches"),
        ("POST", "/api/lists"),
    ] {
        let body = json!({"name": "X", "phone": "900000002", "role_id": boss, "branch_id": null, "archived": true, "note": "", "can": {}, "address": "", "map_url": "", "list": "tags"});
        let got = clerk.send(method, uri, body).await;
        assert_eq!(got.0, StatusCode::FORBIDDEN, "{method} {uri}");
    }

    // Rol ruxsati darrov ishlaydi, bo'limda yo'q daraja qabul qilinmaydi.
    let role = |name: &str, can: Value| json!({"name": name, "note": "", "can": can});
    let uri = format!("/api/roles/{clerk_role}");
    let bad = role("Qabul xodimi", json!({"kassa": 1}));
    assert_eq!(
        owner.send("PUT", &uri, bad).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let can = json!({"lidlar": 2, "tarix": 2, "kassa": 0});
    assert_eq!(
        owner.send("PUT", &uri, role("Qabul xodimi", can)).await.0,
        OK
    );
    assert_eq!(clerk.get("/api/audit").await.0, OK);
    let (_, me) = clerk.get("/api/me").await;
    assert_eq!(me["can"], json!({"lidlar": 2, "tarix": 2}));
    let (_, logins) = clerk.get("/api/logins").await;
    assert!(logins["rows"][0]["phone"].is_null(), "telefon ruxsati yo'q");

    // Rahbar roli o'zgarmaydi, band va asosiy rol arxivlanmaydi, nom takrorlanmaydi.
    let boss_uri = format!("/api/roles/{boss}");
    let conflict = StatusCode::CONFLICT;
    let body = role("Boshqa", json!({}));
    assert_eq!(owner.send("PUT", &boss_uri, body).await.0, conflict);
    let away = json!({"archived": true});
    for r in [&boss, &clerk_role, &id("O'qituvchi")] {
        let uri = format!("/api/roles/{r}/archive");
        assert_eq!(owner.send("POST", &uri, away.clone()).await.0, conflict);
    }
    let body = role("qabul XODIMI", json!({}));
    assert_eq!(owner.send("POST", "/api/roles", body).await.0, conflict);

    // Oxirgi rahbar o'zini tushira ham, arxivlay ham olmaydi.
    let (_, me) = owner.get("/api/me").await;
    let mine = format!("/api/staff/{}", me["id"]);
    let body = json!({"name": "Rahbar", "phone": "900000001", "role_id": clerk_role, "branch_id": null, "password": null});
    assert_eq!(owner.send("PUT", &mine, body).await.0, conflict);
    let uri = format!("{mine}/archive");
    assert_eq!(owner.send("POST", &uri, away.clone()).await.0, conflict);

    // Arxivlangan xodim shu zahoti chiqib ketadi va qayta kira olmaydi, qaytarilsa kiradi.
    let uri = format!("{staff_uri}/archive");
    assert_eq!(owner.send("POST", &uri, away).await.0, OK);
    let no = StatusCode::UNAUTHORIZED;
    assert_eq!(clerk.get("/api/me").await.0, no);
    assert_eq!(clerk.login("900000002", PASSWORD).await, no);
    let back = json!({"archived": false});
    assert_eq!(owner.send("POST", &uri, back).await.0, OK);
    assert_eq!(clerk.login("900000002", PASSWORD).await, OK);
    clerk
}

async fn settings(owner: &mut Browser, clerk: &Browser) {
    let mut clerk = clerk.clone();
    let branch = |name: &str| json!({"name": name, "address": "Markaz", "map_url": ""});
    let (status, id) = owner.send("POST", "/api/branches", branch("Markaz")).await;
    assert_eq!(status, OK, "{id}");
    let again = owner
        .send("POST", "/api/branches", branch("markaz"))
        .await
        .0;
    assert_eq!(again, StatusCode::CONFLICT);
    let mut bad = branch("Yangi");
    bad["map_url"] = json!("javascript:alert(1)");
    assert_eq!(
        owner.send("POST", "/api/branches", bad).await.0,
        StatusCode::UNPROCESSABLE_ENTITY
    );

    // Filialga bog'langan xodim umumiy tarixni ko'rmaydi, filiali band bo'lsa arxivlanmaydi.
    let (_, me) = clerk.get("/api/me").await;
    let (_, people) = owner.get("/api/staff").await;
    let mut row = people
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == me["id"])
        .unwrap()
        .clone();
    row["branch_id"] = id.clone();
    let uri = format!("/api/staff/{}", me["id"]);
    assert_eq!(owner.send("PUT", &uri, row).await.0, OK);
    assert_eq!(clerk.get("/api/me").await.1["branch_id"], id);
    assert_eq!(clerk.get("/api/audit").await.0, StatusCode::FORBIDDEN);
    let uri = format!("/api/branches/{id}/archive");
    let away = json!({"archived": true});
    let got = owner.send("POST", &uri, away.clone()).await.0;
    assert_eq!(got, StatusCode::CONFLICT);

    // Ro'yxatlar: tizimga kerak element nomi o'zgaradi, arxivlanmaydi.
    let (_, lists) = owner.get("/api/lists").await;
    let stages: Vec<&Value> = lists
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["list"] == "stages")
        .collect();
    assert_eq!(stages[0]["key"], "new");
    let uri = format!("/api/lists/{}", stages[0]["id"]);
    let got = owner
        .send("POST", &format!("{uri}/archive"), away.clone())
        .await;
    assert_eq!(got.0, StatusCode::CONFLICT);
    let body = json!({"list": "stages", "name": "Yangi ariza", "color": "cyan", "value": 2});
    assert_eq!(owner.send("PUT", &uri, body).await.0, OK);
    let ids: Vec<&Value> = stages.iter().rev().map(|i| &i["id"]).collect();
    let body = json!({"list": "stages", "ids": ids});
    assert_eq!(owner.send("POST", "/api/lists/order", body).await.0, OK);
    let (_, lists) = clerk.get("/api/lists").await;
    let after: Vec<&Value> = lists
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["list"] == "stages")
        .collect();
    assert_eq!(after.last().unwrap()["name"], "Yangi ariza");
    assert_eq!(after.last().unwrap()["color"], "cyan");
    for (name, value) in [("Katta", json!(101)), ("", json!(5))] {
        let body = json!({"list": "discounts", "name": name, "color": null, "value": value});
        assert_eq!(
            owner.send("POST", "/api/lists", body).await.0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }

    // Markaz ma'lumoti ikki marta saqlansa ham bitta qator.
    let (_, mut center) = owner.get("/api/center").await;
    for hours in ["09:00–18:00", "09:00–20:00"] {
        center["hours"] = json!(hours);
        assert_eq!(owner.send("PUT", "/api/center", center.clone()).await.0, OK);
    }
    assert_eq!(owner.get("/api/center").await.1["hours"], "09:00–20:00");
}

async fn history(db: &DatabaseConnection, owner: &mut Browser, clerk: &Browser) {
    let (_, page) = owner.get("/api/audit").await;
    let last = &page["rows"][0];
    assert_eq!(last["who"], "Rahbar");
    assert_eq!(
        last["changes"],
        json!(["Ish vaqti: 09:00–18:00 → 09:00–20:00"])
    );
    let total = page["total"].as_u64().unwrap();
    assert!(total > 8, "{total}");
    let (_, found) = owner.get("/api/audit?q=YANGI%20ariza&kind=edit").await;
    assert_eq!(found["total"], 1, "{found}");
    // Raqam tarixga yozilmaydi, faqat o'zgargani.
    let (_, all) = owner.get("/api/audit?q=900000002").await;
    assert_eq!(all["total"], 0, "{all}");
    // Tarixni baza darajasida ham o'zgartirib bo'lmaydi.
    for sql in ["UPDATE audit SET who = 'x'", "DELETE FROM audit"] {
        assert!(db.execute_unprepared(sql).await.is_err(), "{sql}");
    }
    assert_eq!(owner.get("/api/audit").await.1["total"], total);

    let (_, page) = owner.get("/api/logins?state=failed").await;
    assert_eq!(page["rows"][0]["who"], "Kamola");
    let (_, page) = owner.get("/api/logins?q=kamola&state=open").await;
    assert_eq!(page["total"], 1, "{page}");
    // Rahbar istalgan qurilmani chiqaradi, xodim esa begonanikini topa olmaydi.
    let mut clerk = clerk.clone();
    let end = |id: &Value| format!("/api/sessions/{id}/end");
    let (_, mine) = owner.get("/api/me/sessions").await;
    let got = clerk.send("POST", &end(&mine[0]["id"]), json!({})).await.0;
    assert_eq!(got, StatusCode::NOT_FOUND);
    let id = &page["rows"][0]["session_id"];
    assert_eq!(owner.send("POST", &end(id), json!({})).await.0, OK);
    assert_eq!(clerk.get("/api/me").await.0, StatusCode::UNAUTHORIZED);
}

/// Ikki backendga birdan yuborilgan xato parollar ham umumiy chegaradan o'tmaydi.
async fn limits(db: &DatabaseConnection, apps: &[Router; 2]) {
    staff::rescue_owner(db, "Ikkinchi", "900000005", PASSWORD.into())
        .await
        .unwrap();
    let tries: Vec<_> = (0..20)
        .map(|i| {
            let mut thief = Browser::new(&apps[i % 2], "10.6.6.6");
            tokio::spawn(async move { thief.login("900000005", "taxmin-parol").await })
        })
        .collect();
    let mut tested = 0;
    for t in tries {
        match t.await.unwrap() {
            StatusCode::UNAUTHORIZED => tested += 1,
            other => assert_eq!(other, StatusCode::TOO_MANY_REQUESTS),
        }
    }
    assert!(tested <= 5, "{tested} ta parol tekshirildi");
    let mut thief = Browser::new(&apps[0], "10.6.6.6");
    let got = thief.login("900000005", PASSWORD).await;
    assert_eq!(
        got,
        StatusCode::TOO_MANY_REQUESTS,
        "to'g'ri parol ham kutadi"
    );
    // Egasi o'z joyidan kiraveradi.
    let mut real = Browser::new(&apps[0], "10.0.0.7");
    assert_eq!(real.login("900000005", PASSWORD).await, OK);
    let count = account::Entity::find().count(db).await.unwrap();
    assert_eq!(count, 3);
}

/// Noto'g'ri sir rad etiladi, takror update bir marta yoziladi.
async fn webhook(db: &DatabaseConnection, apps: &[Router; 2]) {
    let update = json!({"update_id": 7, "message": {"message_id": 1, "date": 1_797_900_000, "text": "/start",
        "chat": {"id": 5, "type": "private"}, "from": {"id": 5, "is_bot": false, "first_name": "Test"}}});
    for (i, secret, want) in [
        (0, "xato", StatusCode::UNAUTHORIZED),
        (0, "", StatusCode::UNAUTHORIZED),
        (0, "sir", OK),
        (1, "sir", OK),
    ] {
        let got = Browser::new(&apps[i], "10.0.0.8")
            .send_from(secret, "POST", "/api/telegram/webhook", update.clone())
            .await;
        assert_eq!(got.0, want, "{secret}");
    }
    assert_eq!(telegram::Entity::find().count(db).await.unwrap(), 1);
}
