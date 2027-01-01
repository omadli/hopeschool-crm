//! Bitta test to'plami ikkala bazada: TEST_DATABASE_URL berilmasa SQLite.
use std::sync::{Arc, Mutex};

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use chrono::{Datelike, Days, NaiveDate};
use crm::{AppState, connect, entity::account, migration::Migrator, router, staff, telegram};
use sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseConnection, EntityTrait, PaginatorTrait, QueryFilter,
    Statement,
};
use sea_orm_migration::MigratorTrait;
use serde_json::{Value, json};
use tower::ServiceExt;

const OK: StatusCode = StatusCode::OK;
const PASSWORD: &str = "juda-maxfiy-1";
const SITE_KEY: &str = "sinov-kaliti-sinov-kaliti-sinov-kaliti";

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
    /// Rasm: JSON emas, baytlar.
    async fn raw(&self, method: &str, uri: &str, body: Vec<u8>) -> (StatusCode, Vec<u8>) {
        let req = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "image/jpeg")
            .header("sec-fetch-site", "same-origin")
            .header("cookie", &self.cookie)
            .body(Body::from(body))
            .unwrap();
        let res = self.app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        (
            status,
            to_bytes(res.into_body(), 1 << 20).await.unwrap().to_vec(),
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

/// Telefon surati kabi: ichida joylashuv yozilgan JPEG.
fn picture(w: u32, h: u32) -> Vec<u8> {
    let mut out = std::io::Cursor::new(vec![]);
    let img = image::RgbImage::from_pixel(w, h, image::Rgb([200, 30, 30]));
    img.write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
    let mut out = out.into_inner();
    out.splice(2..2, *b"\xff\xfe\x00\x09GPSJOYI");
    out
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
            bot: None,
            site_key: Some(SITE_KEY.into()),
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
    let study = Study::open(&apps, &mut owner).await;
    timetable(&apps, &mut owner, &study).await;
    students(&apps, &mut owner, &study).await;
    import(&mut owner, &study).await;
    payments(&db, &apps, &mut owner, &study).await;
    relief(&db, &mut owner, &study).await;
    journal(&db, &apps, &mut owner, &study).await;
    family(&db, &apps, &mut owner, &study).await;
    group_chat(&db, &mut owner, &study).await;
    parents_bot(&db, &mut owner, &study).await;
    letters(&db, &mut owner, &study).await;
    shots(&db, &mut owner, &study).await;
    todos(&db, &mut owner).await;
    telegram_cabinet(&db, &mut owner).await;
    till(&apps, &mut owner, &study).await;
    nudges(&db, &mut owner).await;
    wages(&db, &apps, &mut owner).await;
    leads(&db, &apps, &mut owner, &study).await;
    forms(&apps, &mut owner, &study).await;
    site(&apps, &mut owner).await;
    erasing(&db, &apps, &mut owner, &study).await;
    webhook(&db, &apps).await;
}

/// Ochiq ro'yxatda yo'q har bir manzil kirmagan odamga yopiq.
async fn closed_by_default(app: &Router) {
    let open = [
        ("get", "/api/health/ready"),
        ("get", "/api/center"),
        ("post", "/api/open/forms"),
        ("post", "/api/open/site"),
        // Kirish o'rniga imzo so'raydi: `site` sinovi
        ("get", "/api/open/site"),
        ("get", "/api/open/forms/{slug}"),
        ("post", "/api/login"),
        ("post", "/api/login/telegram"),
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
        let body = json!({"name": "X", "phone": "900000002", "role_id": boss, "branch_id": null, "archived": true, "note": "", "can": {}, "address": "", "map_url": "", "rooms": [], "list": "tags"});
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
    // Xabar yozish ruxsatisiz: yozolmaydi, sanay olmaydi, o'qiy olmaydi.
    let all = json!({"scope": "hamma", "ids": [], "side": "ota", "text": "Salom"});
    for (method, uri) in [
        ("GET", "/api/letters"),
        ("POST", "/api/letters"),
        ("POST", "/api/letters/reach"),
    ] {
        let got = clerk.send(method, uri, all.clone()).await.0;
        assert_eq!(got, StatusCode::FORBIDDEN, "{method} {uri}");
    }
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
    let branch = |name: &str| json!({"name": name, "address": "Markaz", "map_url": "", "rooms": [{"id": null, "name": "1-xona"}]});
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
    assert_eq!(center["trial_lessons"], 3);
    for n in [0, 31] {
        center["trial_lessons"] = json!(n);
        assert_eq!(
            owner.send("PUT", "/api/center", center.clone()).await.0,
            BAD
        );
    }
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
    // Filtrlar: qurilma, yo'li, kuni. Qurilma ma'lumotining o'zidan ham topiladi.
    let total = async |owner: &mut Browser, q: &str| {
        let (status, page) = owner.get(&format!("/api/logins?{q}")).await;
        assert_eq!(status, OK, "{page}");
        page["total"].as_i64().unwrap()
    };
    let all = total(owner, "").await;
    let sql = "INSERT INTO login (at, phone, ok, how, ip, agent, new_device) VALUES \
        ('2020-01-01T19:00:00+00:00', '911110000', FALSE, 'telegram', '10.7.7.7', 'Mozilla/5.0 (iPhone; Sinov) Safari/605', FALSE)";
    db.execute_unprepared(sql).await.unwrap();
    for (q, want) in [
        ("gadget=phone", 1),
        ("gadget=computer", all),
        ("how=telegram", 1),
        ("how=password", all),
        ("q=iphone%3B%20sinov", 1),
        // Toshkentda bu allaqachon 2-yanvar.
        ("from=2020-01-02&to=2020-01-02", 1),
        ("to=2020-01-01", 0),
        ("from=2020-01-03", all),
    ] {
        assert_eq!(total(owner, q).await, want, "{q}");
    }
    let sql = "DELETE FROM login WHERE ip = '10.7.7.7'";
    db.execute_unprepared(sql).await.unwrap();
    assert_eq!(owner.get("/api/audit?to=2020-01-01").await.1["total"], 0);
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
    // Birdan kelganda 5 tadan kami tekshirilishi ham mumkin, rad etilganlari sanalmaydi: qolganini to'ldiramiz.
    for _ in tested..5 {
        let got = thief.login("900000005", "taxmin-parol").await;
        assert_eq!(got, StatusCode::UNAUTHORIZED);
    }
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
    let seen = telegram::Entity::find().filter(telegram::Column::UpdateId.eq(7));
    assert_eq!(seen.count(db).await.unwrap(), 1);
    // O'qib bo'lmaydigan xabar navbatni to'smaydi.
    let odd = json!({"update_id": "?"});
    let got = Browser::new(&apps[0], "10.0.0.8")
        .send_from("sir", "POST", "/api/telegram/webhook", odd)
        .await;
    assert_eq!(got.0, OK);
}

const CONFLICT: StatusCode = StatusCode::CONFLICT;
const BAD: StatusCode = StatusCode::UNPROCESSABLE_ENTITY;
const MISSING: StatusCode = StatusCode::NOT_FOUND;
const NO: StatusCode = StatusCode::FORBIDDEN;

/// Ikki filial, ikki o'qituvchi va ikkinchi filialga bog'langan, raqam ko'rmaydigan administrator.
struct Study {
    here: Value,
    there: Value,
    rooms: Vec<Value>,
    far_room: Value,
    /// O'qituvchilar id'si
    ali: Value,
    vali: Value,
    teacher: Browser,
    admin: Browser,
    /// Kamida bir hafta keyingi dushanba
    monday: NaiveDate,
}
impl Study {
    async fn open(apps: &[Router; 2], owner: &mut Browser) -> Self {
        let (_, all) = owner.get("/api/branches").await;
        let here = all[0]["id"].clone();
        let mut form = all[0].clone();
        form["rooms"] = json!([form["rooms"][0], {"id": null, "name": "2-xona"}]);
        let uri = format!("/api/branches/{here}");
        assert_eq!(owner.send("PUT", &uri, form.clone()).await.0, OK);
        form["rooms"] = json!([{"id": null, "name": "A"}, {"id": null, "name": "a"}]);
        assert_eq!(owner.send("PUT", &uri, form).await.0, CONFLICT);
        let body = json!({"name": "Olis", "address": "", "map_url": "", "rooms": [{"id": null, "name": "Zal"}]});
        let there = owner.send("POST", "/api/branches", body).await.1;
        let (_, all) = owner.get("/api/branches").await;
        let rooms = |b: &Value| {
            let row = all.as_array().unwrap().iter().find(|x| x["id"] == *b);
            row.unwrap()["rooms"].as_array().unwrap().clone()
        };
        let (_, roles) = owner.get("/api/roles").await;
        let list = roles.as_array().unwrap();
        let teacher_role = list
            .iter()
            .find(|r| r["key"] == "teacher" || r["name"] == "O'qituvchi");
        let teacher_role = teacher_role.unwrap()["id"].clone();
        let body = json!({"name": "Administrator", "note": "", "can": {"oquvchilar": 2, "guruhlar": 2, "kochir": 2, "arxiv": 2}});
        let (status, admin_role) = owner.send("POST", "/api/roles", body).await;
        assert_eq!(status, OK, "{admin_role}");
        let mut ids = vec![];
        let mut browsers = vec![];
        for (i, (name, role, branch)) in [
            ("Ali", &teacher_role, &here),
            ("Vali", &teacher_role, &here),
            ("Olim", &admin_role, &there),
        ]
        .into_iter()
        .enumerate()
        {
            let phone = format!("9100000{i}0");
            let body = json!({"name": name, "phone": phone, "role_id": role, "branch_id": branch, "password": "vaqtincha-1"});
            let (status, id) = owner.send("POST", "/api/staff", body).await;
            assert_eq!(status, OK, "{id}");
            let mut b = Browser::new(&apps[i % 2], "10.1.0.1");
            assert_eq!(b.login(&phone, "vaqtincha-1").await, OK);
            let body = json!({"old": "vaqtincha-1", "new": PASSWORD});
            assert_eq!(b.send("POST", "/api/me/password", body).await.0, OK);
            ids.push(id);
            browsers.push(b);
        }
        let today = crm::timetable::today();
        let ahead = 14 - today.weekday().num_days_from_monday() as u64;
        Self {
            rooms: rooms(&here).iter().map(|r| r["id"].clone()).collect(),
            far_room: rooms(&there)[0]["id"].clone(),
            here,
            there,
            admin: browsers.pop().unwrap(),
            vali: ids[1].clone(),
            ali: ids[0].clone(),
            teacher: browsers.swap_remove(0),
            monday: today + Days::new(ahead),
        }
    }
    fn day(&self, n: u64) -> NaiveDate {
        self.monday + Days::new(n)
    }
    /// Du-Cho-Ju guruh, bugundan.
    fn group(&self, name: &str, teacher: &Value, start: &str, end: &str, room: &Value) -> Value {
        json!({"name": name, "course_id": null, "branch_id": self.here, "teacher_id": teacher, "price": 300_000, "capacity": 12,
            "plan": {"from": crm::timetable::today(), "days": [5, 1, 3], "start": start, "end": end, "room_id": room}})
    }
    async fn id_of(&self, b: &mut Browser, name: &str) -> i64 {
        let (_, all) = b.get("/api/groups").await;
        let row = all.as_array().unwrap().iter().find(|g| g["name"] == name);
        row.unwrap_or_else(|| panic!("{name}: {all}"))["id"]
            .as_i64()
            .unwrap()
    }
}
fn slot(day: NaiveDate, start: &str, end: &str, room: &Value) -> Value {
    json!({"day": day, "start": start, "end": end, "room_id": room})
}
fn moving(from: NaiveDate, to: Value, dry: bool) -> Value {
    let mut item = to;
    item["from"] = json!(from);
    json!({"items": [item], "reason": "sinov", "dry": dry})
}

async fn timetable(apps: &[Router; 2], owner: &mut Browser, s: &Study) {
    let (r1, r2) = (&s.rooms[0], &s.rooms[1]);
    // Ikki xodim bir xonani bir vaqtda band qilsa, bittasi oladi.
    let mut second = owner.clone();
    second.app = apps[1].clone();
    for round in 0..5 {
        let a = s.group(&format!("A{round}"), &s.ali, "09:00", "10:30", r1);
        let b = s.group(&format!("B{round}"), &s.vali, "10:00", "11:00", r1);
        let (a, b) = tokio::join!(
            owner.send("POST", "/api/groups", a),
            second.send("POST", "/api/groups", b)
        );
        let mut got = [a.0, b.0];
        got.sort();
        assert_eq!(got, [OK, CONFLICT], "{} {}", a.1, b.1);
        let id = if a.0 == OK { a.1 } else { b.1 };
        let uri = format!("/api/groups/{id}/archive");
        let away = json!({"archived": true});
        assert_eq!(owner.send("POST", &uri, away).await.0, OK);
    }

    let new = |v: Value| ("POST", "/api/groups", v);
    for (want, (method, uri, body)) in [
        (OK, new(s.group("Ingliz", &s.ali, "09:00", "10:30", r1))),
        (
            CONFLICT,
            new(s.group("ingliz", &s.vali, "15:00", "16:00", r1)),
        ),
        (CONFLICT, new(s.group("X", &s.ali, "10:00", "11:00", r2))),
        (BAD, new(s.group("X", &s.vali, "11:00", "10:00", r2))),
        (BAD, new(s.group("X", &s.vali, "25:00", "26:00", r2))),
        (
            BAD,
            new(s.group("X", &s.vali, "12:00", "13:00", &s.far_room)),
        ),
        (OK, new(s.group("Kimyo", &s.vali, "10:30", "12:00", r1))),
    ] {
        let got = owner.send(method, uri, body.clone()).await;
        assert_eq!(got.0, want, "{body} {}", got.1);
    }
    let english = s.id_of(owner, "Ingliz").await;
    let chemistry = s.id_of(owner, "Kimyo").await;
    let mut far = s.group("Olisdagi", &s.ali, "14:00", "15:00", &s.far_room);
    far["branch_id"] = s.there.clone();
    let far_id = owner.send("POST", "/api/groups", far).await.1;

    // O'qituvchi o'zinikini, filial administratori o'z filialinikini ko'radi.
    let (mut teacher, mut admin) = (s.teacher.clone(), s.admin.clone());
    let names = |v: Value| -> Vec<String> {
        let live = v
            .as_array()
            .unwrap()
            .iter()
            .filter(|g| g["archived"] == false);
        live.map(|g| g["name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(
        names(teacher.get("/api/groups").await.1),
        ["Ingliz", "Olisdagi"]
    );
    assert_eq!(names(admin.get("/api/groups").await.1), ["Olisdagi"]);
    assert!(teacher.get("/api/groups").await.1[0]["price"].is_null());
    let week = format!("/api/schedule?from={}&to={}", s.day(0), s.day(6));
    let (_, view) = admin.get(&week).await;
    let foreign = |v: &Value| {
        v["lessons"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l["group_id"] != far_id)
    };
    assert!(!foreign(&view), "{view}");
    assert_eq!(view["lessons"].as_array().unwrap().len(), 3);
    let edit = s.group("Ingliz", &s.ali, "09:00", "10:30", r1);
    let to = moving(s.day(0), slot(s.day(1), "09:00", "10:30", r1), true);
    let free = format!("free?day={}&start=09:00&end=10:30&room_id={r1}", s.day(0));
    for (method, path, body) in [
        ("PUT", "", edit.clone()),
        ("PUT", "/plan", edit["plan"].clone()),
        ("POST", "/archive", json!({"archived": true})),
        ("POST", "/moves", to.clone()),
        ("GET", &format!("/{free}"), Value::Null),
    ] {
        let uri = format!("/api/groups/{english}{path}");
        assert_eq!(
            admin.send(method, &uri, body.clone()).await.0,
            MISSING,
            "{uri}"
        );
        assert_eq!(teacher.send(method, &uri, body).await.0, NO, "{uri}");
    }
    for (method, uri) in [
        ("GET", "/api/teachers"),
        ("POST", "/api/groups"),
        ("POST", "/api/holidays"),
        ("POST", "/api/courses"),
    ] {
        let mut body = edit.clone();
        body["from"] = json!(s.day(0));
        body["to"] = json!(s.day(0));
        body["note"] = json!("");
        assert_eq!(
            teacher.send(method, uri, body).await.0,
            NO,
            "{method} {uri}"
        );
    }
    // Band vaqt boshqa filial guruhiniki bo'lsa, nomi aytilmaydi.
    let mut taken = s.group("Yangi", &s.ali, "09:30", "10:00", &s.far_room);
    taken["branch_id"] = s.there.clone();
    let (status, body) = admin.send("POST", "/api/groups", taken).await;
    assert_eq!(status, CONFLICT);
    assert!(!body.to_string().contains("Ingliz"), "{body}");

    // Ko'chirish: tekshirish hech narsa yozmaydi, ikki kishi bir joyga ko'chirsa bittasi oladi.
    let uri = format!("/api/groups/{english}/moves");
    let (status, dry) = owner.send("POST", &uri, to).await;
    assert_eq!((status, &dry[0]["error"]), (OK, &Value::Null));
    let (a, b) = (
        moving(s.day(0), slot(s.day(1), "15:00", "16:30", r2), false),
        moving(s.day(0), slot(s.day(1), "15:30", "17:00", r2), false),
    );
    let other = format!("/api/groups/{chemistry}/moves");
    let (a, b) = tokio::join!(owner.send("POST", &uri, a), second.send("POST", &other, b));
    let mut got = [a.0, b.0];
    got.sort();
    assert_eq!(got, [OK, CONFLICT], "{} {}", a.1, b.1);
    let winner = if a.0 == OK { english } else { chemistry };
    let (_, view) = owner.get(&week).await;
    let lessons = view["lessons"].as_array().unwrap();
    let moved: Vec<_> = lessons.iter().filter(|l| !l["moved"].is_null()).collect();
    assert_eq!(moved.len(), 1, "{view}");
    assert_eq!(moved[0]["group_id"], winner);
    assert_eq!(moved[0]["day"], json!(s.day(1)));
    assert_eq!(view["gone"][0]["day"], json!(s.day(0)));
    // Yana ko'chirilsa o'sha yozuv, qaytarilsa o'z kuni.
    let uri = format!("/api/groups/{winner}/moves");
    let again = moving(s.day(1), slot(s.day(3), "15:00", "16:30", r2), false);
    assert_eq!(owner.send("POST", &uri, again).await.0, OK);
    let undo = format!("/api/moves/{}/undo", moved[0]["moved"]["id"]);
    assert_eq!(teacher.send("POST", &undo, json!({})).await.0, NO);
    assert_eq!(admin.send("POST", &undo, json!({})).await.0, MISSING);

    // Ko'chgan dars turgan kunga bayram qo'yilmaydi, ishlatilayotgan xona olinmaydi.
    let day = |n| json!({"name": "Bayram", "from": s.day(n), "to": s.day(n)});
    assert_eq!(
        owner.send("POST", "/api/holidays", day(3)).await.0,
        CONFLICT
    );
    assert_eq!(owner.send("POST", &undo, json!({})).await.0, OK);
    assert_eq!(owner.send("POST", &undo, json!({})).await.0, MISSING);
    let (status, holiday) = owner.send("POST", "/api/holidays", day(4)).await;
    assert_eq!(status, OK);
    let (_, view) = owner.get(&week).await;
    assert_eq!(view["lessons"].as_array().unwrap().len(), 6, "{view}");
    assert_eq!(view["holidays"][0]["name"], "Bayram");
    let uri = format!("/api/holidays/{holiday}/archive");
    assert_eq!(
        owner.send("POST", &uri, json!({"archived": true})).await.0,
        OK
    );
    off_and_extra(owner, s, (english, chemistry)).await;
    let (_, all) = owner.get("/api/branches").await;
    let mut form = all
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["id"] == s.here)
        .unwrap()
        .clone();
    form["rooms"].as_array_mut().unwrap().remove(0);
    let uri = format!("/api/branches/{}", s.here);
    let (status, body) = owner.send("PUT", &uri, form).await;
    assert_eq!(status, CONFLICT);
    assert!(body.to_string().contains("1-xona"), "{body}");
    let uri = format!("/api/staff/{}/archive", s.ali);
    assert_eq!(
        owner.send("POST", &uri, json!({"archived": true})).await.0,
        CONFLICT
    );

    // Taklif: ikkala dars ham bo'sh, turli kunlarga tushadi va shu holicha saqlanadi.
    let uri = format!(
        "/api/groups/{english}/suggest?from={}&to={}",
        s.day(0),
        s.day(2)
    );
    let (_, tips) = owner.get(&uri).await;
    let tips = tips.as_array().unwrap();
    assert_eq!(tips.len(), 2);
    let items: Vec<Value> = tips
        .iter()
        .map(|t| {
            let mut to = t["to"].clone();
            to["from"] = t["now"]["day"].clone();
            to
        })
        .collect();
    let body = json!({"items": items, "reason": "", "dry": false});
    let uri = format!("/api/groups/{english}/moves");
    let got = owner.send("POST", &uri, body).await;
    assert_eq!(got.0, OK, "{}", got.1);
    let (_, days) = owner
        .get(&format!(
            "/api/groups/{english}/{}",
            free.replace(&s.day(0).to_string(), &s.day(4).to_string())
        ))
        .await;
    assert!(!days.as_array().unwrap().is_empty());

    // Doimiy jadval: eski darslar joyida, keyingi ko'chirishlar bekor.
    let plan =
        json!({"from": s.day(7), "days": [2, 4], "start": "17:00", "end": "18:00", "room_id": r2});
    let uri = format!("/api/groups/{english}/plan");
    let (_, all) = owner
        .get(&format!(
            "/api/schedule?from={}&to={}&group={english}",
            s.day(0),
            s.day(13)
        ))
        .await;
    let straddles =
        all["lessons"].as_array().unwrap().iter().any(|l| {
            !l["moved"].is_null() && l["day"].as_str() >= Some(s.day(7).to_string().as_str())
        });
    assert!(!straddles, "taklif bir hafta ichida: {all}");
    let got = owner.send("PUT", &uri, plan.clone()).await;
    assert_eq!(got.0, OK, "{}", got.1);
    assert_eq!(
        owner.send("PUT", &uri, plan).await.0,
        CONFLICT,
        "o'zgarmadi"
    );
    let (_, all) = owner
        .get(&format!(
            "/api/schedule?from={}&to={}&group={english}",
            s.day(7),
            s.day(13)
        ))
        .await;
    let days: Vec<_> = all["lessons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["day"].clone())
        .collect();
    assert_eq!(days, [json!(s.day(8)), json!(s.day(10))]);
    let id = english;
    let (_, all) = owner.get("/api/groups").await;
    let row = all
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == id)
        .unwrap();
    assert_eq!(row["plan"]["days"], json!([1, 3, 5]));
    assert_eq!(row["next"]["days"], json!([2, 4]));
}

/// Darsni bekor qilish, tiklash va jadvaldan tashqari dars.
async fn off_and_extra(owner: &mut Browser, s: &Study, (group, other): (i64, i64)) {
    let (mut teacher, mut admin) = (s.teacher.clone(), s.admin.clone());
    let week = format!("/api/schedule?from={}&to={}", s.day(0), s.day(6));
    let count = |v: &Value, key: &str| v[key].as_array().unwrap().len();
    let off = format!("/api/groups/{group}/off");
    let days = |n: &[u64]| {
        let days: Vec<_> = n.iter().map(|n| s.day(*n)).collect();
        json!({"days": days, "reason": "o'qituvchi kasal"})
    };
    let extra = |n: u64, start: &str, end: &str, dry: bool| {
        let mut body = slot(s.day(n), start, end, &s.rooms[1]);
        body["reason"] = json!("");
        body["dry"] = json!(dry);
        body
    };
    let add = format!("/api/groups/{group}/extra");
    for (uri, body) in [
        (&off, days(&[0])),
        (&add, extra(1, "15:00", "16:00", false)),
    ] {
        assert_eq!(teacher.send("POST", uri, body.clone()).await.0, NO);
        assert_eq!(admin.send("POST", uri, body).await.0, MISSING);
    }
    let (_, before) = owner.get(&week).await;
    // Bittasi bo'lmaydigan kun bo'lsa, hech biri bekor bo'lmaydi.
    for (want, n) in [
        (BAD, &[][..]),
        (CONFLICT, &[0, 1]),
        (OK, &[0, 2]),
        (CONFLICT, &[0]),
    ] {
        let got = owner.send("POST", &off, days(n)).await;
        assert_eq!(got.0, want, "{n:?} {}", got.1);
    }
    let (_, view) = owner.get(&week).await;
    assert_eq!(count(&view, "lessons"), count(&before, "lessons") - 2);
    assert_eq!(count(&view, "cancelled"), 2, "{view}");
    let one = view["cancelled"][0].clone();
    assert_eq!(
        (&one["reason"], &one["start"], &one["stuck"]),
        (&json!("o'qituvchi kasal"), &json!("09:00"), &Value::Null)
    );
    // Bekor qilingan kunga dars qo'yilmaydi, tekshiruvning o'zi hech narsa yozmaydi.
    let (_, dry) = owner
        .send("POST", &add, extra(0, "15:00", "16:00", true))
        .await;
    assert!(dry["error"].as_str().unwrap().contains("bekor"), "{dry}");
    for dry in [true, false] {
        let got = owner
            .send("POST", &add, extra(1, "15:00", "16:00", dry))
            .await;
        assert_eq!((got.0, &got.1["error"]), (OK, &Value::Null));
    }
    let again = extra(1, "17:00", "18:00", false);
    assert_eq!(owner.send("POST", &add, again).await.0, CONFLICT);
    let there = format!("/api/groups/{other}/extra");
    let busy = extra(1, "15:30", "16:30", false);
    assert_eq!(owner.send("POST", &there, busy).await.0, CONFLICT);
    let free = format!(
        "/api/groups/{group}/free?start=15:00&end=16:00&room_id={}",
        s.rooms[1]
    );
    let (_, open) = owner.get(&free).await;
    let open = open.as_array().unwrap();
    assert!(
        !open.is_empty() && !open.contains(&json!(s.day(1))),
        "{open:?}"
    );
    // Qo'shimcha dars ko'chirilsa ham qo'shimcha, bekor qilinsa izsiz ketadi.
    let holiday = |n| json!({"name": "Bayram", "from": s.day(n), "to": s.day(n)});
    let got = owner.send("POST", "/api/holidays", holiday(1)).await;
    assert_eq!(got.0, CONFLICT);
    let to = moving(
        s.day(1),
        slot(s.day(3), "15:00", "16:00", &s.rooms[1]),
        false,
    );
    let uri = format!("/api/groups/{group}/moves");
    assert_eq!(owner.send("POST", &uri, to).await.0, OK);
    let (_, view) = owner.get(&week).await;
    let lessons = view["lessons"].as_array().unwrap();
    let own: Vec<_> = lessons.iter().filter(|l| !l["extra"].is_null()).collect();
    assert_eq!(own.len(), 1, "{view}");
    assert_eq!(
        (&own[0]["day"], &own[0]["moved"]),
        (&json!(s.day(3)), &Value::Null)
    );
    assert_eq!(owner.send("POST", &off, days(&[3])).await.0, OK);
    // Tiklash
    for x in view["cancelled"].as_array().unwrap() {
        let undo = format!("/api/offs/{}/undo", x["id"]);
        assert_eq!(teacher.send("POST", &undo, json!({})).await.0, NO);
        assert_eq!(admin.send("POST", &undo, json!({})).await.0, MISSING);
        assert_eq!(owner.send("POST", &undo, json!({})).await.0, OK);
        assert_eq!(owner.send("POST", &undo, json!({})).await.0, MISSING);
    }
    assert_eq!(owner.get(&week).await.1, before);
}

async fn students(apps: &[Router; 2], owner: &mut Browser, s: &Study) {
    let (mut teacher, mut admin) = (s.teacher.clone(), s.admin.clone());
    let english = s.id_of(owner, "Ingliz").await;
    let chemistry = s.id_of(owner, "Kimyo").await;
    let far = s.id_of(owner, "Olisdagi").await;
    let new = |name: &str, phone: &str, parent: &str, group: Option<i64>| json!({"name": name, "phone": phone, "parent_name": "", "parent_phone": parent, "group_id": group, "trial": true});
    let uri = "/api/students";
    // Bitta bola ikki joydan bir vaqtda yozilsa ham bitta.
    let mut second = owner.clone();
    second.app = apps[1].clone();
    let body = new("Madina", "93 111 22 33", "", Some(chemistry));
    let (a, b) = tokio::join!(
        owner.send("POST", uri, body.clone()),
        second.send("POST", uri, body)
    );
    let mut got = [a.0, b.0];
    got.sort();
    assert_eq!(got, [OK, CONFLICT]);
    let madina = if a.0 == OK { a.1 } else { b.1 };
    for (want, body) in [
        (BAD, new("", "931112233", "", None)),
        (BAD, new("Raqamsiz", "", "", None)),
        (BAD, new("Chala", "93111", "", None)),
        (CONFLICT, new("MADINA", "", "931112233", None)),
        (OK, new("Ukasi", "931112233", "", Some(english))), // aka-uka bitta raqamda
        (OK, new("Guruhsiz", "", "935554433", None)),
    ] {
        assert_eq!(
            owner.send("POST", uri, body.clone()).await.0,
            want,
            "{body}"
        );
    }
    assert_eq!(
        teacher
            .send("POST", uri, new("Yangi", "937000001", "", None))
            .await
            .0,
        BAD
    );
    assert_eq!(
        teacher
            .send("POST", uri, new("Yangi", "937000001", "", Some(chemistry)))
            .await
            .0,
        BAD
    );

    // Kim kimni ko'radi.
    let names = |v: Value| -> Vec<String> {
        let rows = v["rows"].as_array().unwrap().iter();
        rows.map(|r| r["name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(
        names(owner.get(uri).await.1),
        ["Guruhsiz", "Madina", "Ukasi"]
    );
    assert_eq!(names(teacher.get(uri).await.1), ["Ukasi"]);
    assert_eq!(names(admin.get(uri).await.1), ["Guruhsiz"]);
    let one = format!("{uri}/{madina}");
    let (_, me) = owner.get(&one).await;
    let enroll = me["enrolls"][0]["id"].clone();
    assert_eq!(
        (&me["status"], &me["phone"]),
        (&json!("sinov"), &json!("931112233"))
    );
    for (method, path, body) in [
        ("GET", one.clone(), Value::Null),
        ("PUT", one.clone(), new("X", "931112233", "", None)),
        ("POST", format!("{one}/notes"), json!({"text": "x"})),
        (
            "POST",
            format!("{one}/enrolls"),
            json!({"group_id": far, "trial": false}),
        ),
        ("POST", format!("/api/enrolls/{enroll}/accept"), json!({})),
    ] {
        assert_eq!(
            teacher.send(method, &path, body.clone()).await.0,
            MISSING,
            "{path}"
        );
        assert_eq!(admin.send(method, &path, body).await.0, MISSING, "{path}");
    }
    let gone = json!({"archived": true});
    let away = format!("{one}/archive");
    assert_eq!(admin.send("POST", &away, gone.clone()).await.0, MISSING);
    assert_eq!(teacher.send("POST", &away, gone.clone()).await.0, NO);
    let left = json!({"left": true});
    let leave = format!("/api/enrolls/{enroll}/leave");
    assert_eq!(teacher.send("POST", &leave, left.clone()).await.0, NO);
    assert_eq!(admin.send("POST", &leave, left.clone()).await.0, MISSING);

    // Raqam ruxsatsiz ko'rinmaydi, qidiruv ham sirni ochmaydi, tahrirlash uni o'chirmaydi.
    let (_, page) = admin.get(uri).await;
    assert!(page["rows"][0]["parent_phone"].is_null(), "{page}");
    assert_eq!(admin.get("/api/students?q=9355").await.1["total"], 0);
    assert_eq!(
        owner.get("/api/students?q=%2B998935554433").await.1["total"],
        1
    );
    let lonely = format!("{uri}/{}", page["rows"][0]["id"]);
    assert_eq!(
        admin
            .send("PUT", &lonely, new("Guruhsizbek", "", "", None))
            .await
            .0,
        OK
    );
    assert_eq!(owner.get(&lonely).await.1["parent_phone"], "935554433");

    // To'liq raqam ismni aytadi va boshqa filialga yozishga yetadi, xato raqam yetmaydi.
    let (_, found) = admin
        .send(
            "POST",
            "/api/students/lookup",
            json!({"phone": "931112233"}),
        )
        .await;
    assert_eq!(found.as_array().unwrap().len(), 2, "{found}");
    assert_eq!(found[0]["groups"], json!([]));
    assert!(found[0].get("phone").is_none());
    let join = |phone: &str| json!({"group_id": far, "trial": false, "phone": phone});
    let enrolls = format!("{one}/enrolls");
    assert_eq!(
        admin.send("POST", &enrolls, join("931112234")).await.0,
        MISSING
    );
    assert_eq!(admin.send("POST", &enrolls, join("931112233")).await.0, OK);
    assert_eq!(
        admin.send("POST", &enrolls, join("931112233")).await.0,
        CONFLICT
    );
    let (_, seen) = admin.get(&one).await;
    assert_eq!(
        seen["enrolls"].as_array().unwrap().len(),
        1,
        "boshqa filialniki ko'rinmaydi"
    );
    assert!(seen["enrolls"][0]["opening_debt"].is_null());
    assert_eq!(admin.send("POST", &away, gone.clone()).await.0, CONFLICT);

    // Sinovdan qabul, chiqarish, shu kuni qaytarish.
    let accept = format!("/api/enrolls/{enroll}/accept");
    assert_eq!(owner.send("POST", &accept, json!({})).await.0, OK);
    assert_eq!(owner.send("POST", &accept, json!({})).await.0, CONFLICT);
    assert_eq!(owner.send("POST", &leave, left).await.0, OK);
    let kimyo = format!("/api/students?group={chemistry}");
    let (_, page) = owner.get(&format!("{kimyo}&status=ketgan")).await;
    assert_eq!(
        (&page["total"], &page["counts"]["faol"]),
        (&json!(1), &json!(0))
    );
    assert_eq!(
        owner.send("POST", &leave, json!({"left": false})).await.0,
        OK
    );
    assert_eq!(
        owner.get(&format!("{kimyo}&status=faol")).await.1["total"],
        1
    );

    // Arxiv ikkala guruhini yopadi, shu kuni qaytarilsa ikkalasi davom etadi, ortiqcha yozuv chiqmaydi.
    assert_eq!(owner.send("POST", &away, gone.clone()).await.0, OK);
    assert_eq!(
        owner.get(&format!("{kimyo}&status=hozir")).await.1["total"],
        0
    );
    assert_eq!(owner.get("/api/students?archived=true").await.1["total"], 1);
    assert_eq!(
        owner.send("POST", &enrolls, join("931112233")).await.0,
        CONFLICT
    );
    let back = json!({"archived": false});
    assert_eq!(owner.send("POST", &away, back.clone()).await.0, OK);
    let (_, me) = owner.get(&one).await;
    let all = me["enrolls"].as_array().unwrap();
    assert_eq!(
        (all.len(), all.iter().filter(|e| e["to"].is_null()).count()),
        (2, 2)
    );

    // Guruh arxivda turganda joyi egallansa, qaytmaydi. Bo'shasa o'quvchisi bilan qaytadi.
    let group = format!("/api/groups/{chemistry}/archive");
    assert_eq!(owner.send("POST", &group, gone.clone()).await.0, OK);
    let body = s.group("Egallagan", &s.vali, "11:00", "12:00", &s.rooms[0]);
    let taker = owner.send("POST", "/api/groups", body).await.1;
    assert_eq!(owner.send("POST", &group, back.clone()).await.0, CONFLICT);
    let taker = format!("/api/groups/{taker}/archive");
    assert_eq!(owner.send("POST", &taker, gone).await.0, OK);
    assert_eq!(owner.send("POST", &group, back).await.0, OK);
    assert_eq!(
        owner.get(&format!("{kimyo}&status=faol")).await.1["total"],
        1
    );

    assert_eq!(
        owner
            .send("POST", &format!("{one}/notes"), json!({"text": " Yaxshi "}))
            .await
            .0,
        OK
    );
    assert_eq!(owner.get(&one).await.1["notes"][0]["text"], "Yaxshi");
    // Raqam tarixga tushmaydi.
    assert_eq!(owner.get("/api/audit?q=931112233").await.1["total"], 0);
}

async fn import(owner: &mut Browser, s: &Study) {
    let uri = "/api/students/import";
    let row = |name: &str, phone: &str, group: &str, debt: i64| json!({"name": name, "phone": phone, "parent_name": "", "parent_phone": "", "group": group, "debt": debt});
    let send = |rows: Vec<Value>, dry: bool| json!({"rows": rows, "dry": dry});
    let states = |v: &Value| -> Vec<String> {
        let all = v.as_array().unwrap().iter();
        all.map(|c| c["state"].as_str().unwrap().to_owned())
            .collect()
    };
    let before = owner.get("/api/students").await.1["total"].clone();
    let good = vec![
        row("Import Bir", "971000001", "kimyo", 150_000),
        row("Import Ikki", "971000002", "", 0),
        row("Import Bir", "971000001", "Kimyo", 150_000), // faylda ikki marta
        row("Madina", "931112233", "Ingliz", 0),
    ];
    let mut bad = good.clone();
    bad.push(row("Xato", "97", "Kimyo", 0));
    bad.push(row("Xato", "971000003", "Yo'q guruh", 0));
    bad.push(row("Xato", "971000003", "", 5));
    let (_, got) = owner.send("POST", uri, send(bad.clone(), true)).await;
    assert_eq!(
        states(&got),
        ["new", "new", "skip", "join", "error", "error", "error"],
        "{got}"
    );
    assert_eq!(owner.send("POST", uri, send(bad, false)).await.0, CONFLICT);
    assert_eq!(
        owner.get("/api/students").await.1["total"],
        before,
        "yo hammasi, yo hech biri"
    );
    assert_eq!(
        owner.send("POST", uri, send(good.clone(), false)).await.0,
        OK
    );
    let (_, got) = owner.send("POST", uri, send(good.clone(), false)).await;
    assert_eq!(states(&got), ["skip"; 4], "qayta yuklash xavfsiz");
    let (_, page) = owner.get("/api/students?q=import%20bir").await;
    assert_eq!(page["rows"][0]["enrolls"][0]["opening_debt"], 150_000);
    for mut b in [s.teacher.clone(), s.admin.clone()] {
        let got = b.send("POST", uri, send(good.clone(), true)).await;
        assert!(got.0 == NO || states(&got.1)[0] == "error", "{}", got.1);
    }
}

/// Oylik hisob, to'lov, qaytarish, bekor qilish va qarzdorlar.
async fn payments(db: &DatabaseConnection, apps: &[Router; 2], owner: &mut Browser, s: &Study) {
    let now = crm::timetable::today();
    let month = now.with_day(1).unwrap();
    let last = month + chrono::Months::new(1) - Days::new(1);
    let (_, off) = owner.get("/api/holidays").await;
    let day = |v: &Value| v.as_str().unwrap().parse::<NaiveDate>().unwrap();
    let off: Vec<_> = off.as_array().unwrap().iter().collect();
    // Har kungi guruh: oyda necha dars borligi sanadan aniq chiqadi.
    let lessons = |from: NaiveDate, to: NaiveDate| {
        let free = |d: &NaiveDate| {
            let on =
                |h: &&&Value| h["archived"] != true && day(&h["from"]) <= *d && *d <= day(&h["to"]);
            !off.iter().any(|h| on(&h))
        };
        from.iter_days()
            .take_while(|d| *d <= to)
            .filter(free)
            .count() as i64
    };
    let all = lessons(month, last);
    let price = |full: i64, own: i64| {
        if own == all {
            full
        } else {
            (full as f64 * own as f64 / all as f64 / 1000.0).round() as i64 * 1000
        }
    };
    let mut form = s.group("Pul", &s.vali, "05:00", "05:30", &s.rooms[1]);
    form["plan"]["days"] = json!([1, 2, 3, 4, 5, 6, 7]);
    let (status, group) = owner.send("POST", "/api/groups", form.clone()).await;
    assert_eq!(status, OK, "{group}");
    let mut ids = vec![];
    for (name, phone, trial) in [
        ("Pul Bir", "972000001", false),
        ("Pul Ikki", "972000002", true),
    ] {
        let body = json!({"name": name, "phone": phone, "parent_name": "", "parent_phone": "", "group_id": group, "trial": trial});
        ids.push(
            owner
                .send("POST", "/api/students", body)
                .await
                .1
                .as_i64()
                .unwrap(),
        );
    }
    let (one, two) = (ids[0], ids[1]);
    let money = async |b: &mut Browser, id: i64| {
        b.get(&format!("/api/students/{id}/money")).await.1[0].clone()
    };
    let rest = lessons(now, last);
    let m = money(owner, one).await;
    let c = &m["charges"][0];
    assert_eq!(
        (&c["lessons"], &c["of_lessons"], &c["amount"]),
        (&json!(rest), &json!(all), &json!(price(300_000, rest))),
        "{m}"
    );
    assert!(
        day(&c["due"]) >= now,
        "birinchi muddat o'tib ketgan bo'lmaydi: {c}"
    );
    assert_eq!((&m["debt"], &m["left"]), (&json!(0), &c["amount"]));

    // Sinovdagidan pul olinmaydi, qabul qilingan kundan hisoblanadi.
    assert_eq!(money(owner, two).await["charges"], json!([]));
    let enroll = |v: &Value| v["enrolls"][0]["id"].as_i64().unwrap();
    let e2 = enroll(&owner.get(&format!("/api/students/{two}")).await.1);
    assert_eq!(
        owner
            .send("POST", &format!("/api/enrolls/{e2}/accept"), json!({}))
            .await
            .0,
        OK
    );
    assert_eq!(
        money(owner, two).await["charges"][0]["amount"],
        price(300_000, rest)
    );

    // Guruh hali boshlanmagan: bo'lmagan dars uchun pul yo'q.
    let mut later = s.group("Pul keyin", &s.vali, "05:40", "06:10", &s.rooms[1]);
    later["plan"]["from"] = json!(month + chrono::Months::new(2));
    let (status, later) = owner.send("POST", "/api/groups", later).await;
    assert_eq!(status, OK, "{later}");
    let body = json!({"name": "Pul Keyin", "phone": "972000003", "parent_name": "", "parent_phone": "", "group_id": later, "trial": false});
    let early = owner
        .send("POST", "/api/students", body)
        .await
        .1
        .as_i64()
        .unwrap();
    let got = money(owner, early).await["charges"].clone();
    assert_eq!(got, json!([]), "bo'lmagan darsga pul");

    // Narx: oddiy o'zgarish keyingi oydan, belgilansa shu oydan.
    let uri = format!("/api/groups/{group}");
    form["price"] = json!(600_000);
    assert_eq!(owner.send("PUT", &uri, form.clone()).await.0, OK);
    assert_eq!(money(owner, one).await["charges"][0]["price"], 300_000);
    form["reprice"] = json!(true);
    assert_eq!(owner.send("PUT", &uri, form.clone()).await.0, OK);
    let due = price(600_000, rest);
    assert_eq!(money(owner, one).await["left"], due);

    // Kirgan kuniyoq chiqsa pul yo'q, qaytsa tiklanadi.
    let e1 = enroll(&owner.get(&format!("/api/students/{one}")).await.1);
    let leave = format!("/api/enrolls/{e1}/leave");
    assert_eq!(
        owner.send("POST", &leave, json!({"left": true})).await.0,
        OK
    );
    assert_eq!(money(owner, one).await["left"], 0);
    assert_eq!(
        owner.send("POST", &leave, json!({"left": false})).await.0,
        OK
    );
    assert_eq!(money(owner, one).await["left"], due);

    // To'lov: ikki marta bosilsa ham, ikki nusxaga borsa ham bitta.
    let (_, lists) = owner.get("/api/lists").await;
    let list = |name: &str| {
        lists
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["list"] == name)
            .unwrap()["id"]
            .clone()
    };
    let (cash, wrong) = (list("methods"), list("costs"));
    let pay = |student: i64, amount: i64, key: &str| json!({"student_id": student, "group_id": group, "amount": amount, "method_id": cash, "day": now, "note": "", "key": key});
    let uri = "/api/receipts";
    let mut second = owner.clone();
    second.app = apps[1].clone();
    let (a, b) = tokio::join!(
        owner.send("POST", uri, pay(one, 1_000, "kalit-0001")),
        second.send("POST", uri, pay(one, 1_000, "kalit-0001"))
    );
    assert_eq!((a.0, b.0, &a.1), (OK, OK, &b.1));
    let first = a.1;
    assert_eq!(
        money(owner, one).await["receipts"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(money(owner, one).await["left"], due - 1_000);
    let mut bad = vec![
        pay(one, 0, "kalit-0002"),
        pay(one, -5, "kalit-0002"),
        pay(one, 1_000, "qisqa"),
    ];
    for (key, value) in [
        ("day", json!(now + Days::new(1))),
        ("day", json!(now - Days::new(40))),
        ("method_id", wrong),
        ("group_id", json!(s.id_of(owner, "Ingliz").await)),
    ] {
        let mut body = pay(one, 1_000, "kalit-0002");
        body[key] = value;
        bad.push(body);
    }
    for body in bad {
        assert_eq!(owner.send("POST", uri, body.clone()).await.0, BAD, "{body}");
    }
    assert_eq!(
        owner
            .send("POST", uri, pay(one, 2_000, "kalit-0001"))
            .await
            .0,
        CONFLICT
    );

    // Ortiqcha to'lov qoldiq bo'ladi, faqat o'shancha qaytariladi.
    assert_eq!(
        owner
            .send("POST", uri, pay(one, due + 49_000, "kalit-0003"))
            .await
            .0,
        OK
    );
    assert_eq!(money(owner, one).await["credit"], 50_000);
    let back = |amount: i64, key: &str| {
        let mut body = pay(one, amount, key);
        body["back"] = json!(true);
        body
    };
    assert_eq!(
        owner.send("POST", uri, back(50_001, "kalit-0004")).await.0,
        CONFLICT
    );
    assert_eq!(
        owner.send("POST", uri, back(50_000, "kalit-0004")).await.0,
        OK
    );
    let m = money(owner, one).await;
    assert_eq!(
        (&m["credit"], &m["left"], &m["debt"]),
        (&json!(0), &json!(0), &json!(0))
    );

    // Bekor qilish: yozuv qoladi, faqat bir marta.
    let cancel = format!("/api/receipts/{first}/cancel");
    assert_eq!(
        owner.send("POST", &cancel, json!({"reason": " "})).await.0,
        BAD
    );
    let body = json!({"reason": "Adashib yozildi"});
    let (a, b) = tokio::join!(
        owner.send("POST", &cancel, body.clone()),
        second.send("POST", &cancel, body.clone())
    );
    let mut got = [a.0, b.0];
    got.sort();
    assert_eq!(got, [OK, CONFLICT]);
    let m = money(owner, one).await;
    assert_eq!(
        (&m["left"], m["receipts"].as_array().unwrap().len()),
        (&json!(1_000), 4)
    );
    let undo = m["receipts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["reversal"] == true)
        .unwrap();
    assert_eq!(
        (&undo["back"], &undo["note"]),
        (&json!(true), &body["reason"])
    );
    assert_eq!(
        owner
            .send(
                "POST",
                &format!("/api/receipts/{}/cancel", undo["id"]),
                body
            )
            .await
            .0,
        CONFLICT
    );
    let (_, page) = owner
        .get(&format!(
            "/api/receipts?month={now}&group={group}&q=pul%20bir"
        ))
        .await;
    assert_eq!(
        (&page["total"], &page["sum"]),
        (&json!(4), &json!(due - 1_000)),
        "{page}"
    );
    assert_eq!(
        owner
            .get(&format!(
                "/api/receipts?month={}&group={group}",
                month - Days::new(1)
            ))
            .await
            .1["total"],
        0
    );

    // O'tgan oyning muddati o'tgan puli: qarz. Eski qarz ham shu ro'yxatda, arxivdagisi ham yo'qolmaydi.
    let before = month - chrono::Months::new(1);
    let sql = format!(
        "INSERT INTO charge (student_id, group_id, month, price, lessons, of_lessons, amount, due) VALUES ({two}, {group}, '{before}', 300000, 30, 30, 300000, '{before}')"
    );
    db.execute_unprepared(&sql).await.unwrap();
    assert_eq!(
        owner
            .send(
                "POST",
                &format!("/api/students/{two}/archive"),
                json!({"archived": true})
            )
            .await
            .0,
        OK
    );
    let (_, list) = owner.get("/api/debtors").await;
    let find = |list: &Value, name: &str| {
        list["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["name"] == name)
            .cloned()
    };
    let row = find(&list, "Pul Ikki").unwrap();
    assert_eq!(
        (&row["debt"], &row["archived"]),
        (&json!(300_000), &json!(true))
    );
    let old = find(&list, "Import Bir").unwrap();
    assert_eq!(old["debt"], 150_000);
    let (_, sums) = owner.get("/api/money").await;
    assert_eq!(
        (&sums["debt"], &sums["debtors"], &sums["due_day"]),
        (&list["sum"], &list["people"], &json!(10))
    );
    let (_, list) = owner.get("/api/debtors?q=IMPORT").await;
    assert_eq!(
        (&list["people"], &list["sum"]),
        (&json!(1), &json!(150_000))
    );
    let mut body = pay(old["student_id"].as_i64().unwrap(), 150_000, "kalit-0005");
    body["group_id"] = old["group_id"].clone();
    assert_eq!(owner.send("POST", uri, body).await.0, OK);
    assert!(find(&owner.get("/api/debtors").await.1, "Import Bir").is_none());

    // Yangi oy: ikki nusxa birga yozsa ham bitta, bori o'zgarmaydi, chala oy qayta to'liq bo'lmaydi.
    let sql = format!(
        "DELETE FROM charge WHERE group_id = {group} AND student_id = {one}; UPDATE enroll SET from_day = '{before}' WHERE id = {e1}; UPDATE group_plan SET from_day = '{before}' WHERE group_id = {group}; DELETE FROM setting WHERE key = 'money.month'"
    );
    db.execute_unprepared(&sql).await.unwrap();
    let kept = money(owner, two).await["charges"].clone();
    let (a, b) = tokio::join!(crm::money::new_month(db), crm::money::new_month(db));
    a.unwrap();
    b.unwrap();
    let m = money(owner, one).await;
    assert_eq!(
        (
            m["charges"].as_array().unwrap().len(),
            &m["charges"][0]["amount"]
        ),
        (1, &json!(600_000)),
        "{m}"
    );
    assert_eq!(money(owner, two).await["charges"], kept);
    // Oy o'rtasida ketdi: o'tgan darslari uchun, bugungisi ham.
    assert_eq!(
        owner.send("POST", &leave, json!({"left": true})).await.0,
        OK
    );
    let own = lessons(month, now);
    assert_eq!(
        money(owner, one).await["charges"][0]["amount"],
        price(600_000, own)
    );

    // Yangi narx ketgan o'quvchini qarzdor qilmaydi.
    let link = format!("/api/groups/{group}");
    form["price"] = json!(900_000);
    assert_eq!(owner.send("PUT", &link, form.clone()).await.0, OK);
    let got = money(owner, one).await["charges"][0]["price"].clone();
    assert_eq!(got, 600_000);

    // To'lov kuni va ruxsatlar.
    for (due_day, want) in [(0, BAD), (29, BAD), (15, OK), (10, OK)] {
        assert_eq!(
            owner
                .send("PUT", "/api/money", json!({"due_day": due_day}))
                .await
                .0,
            want
        );
    }
    let (mut teacher, mut admin) = (s.teacher.clone(), s.admin.clone());
    let own = format!("/api/students/{one}/money");
    for link in ["/api/money", "/api/debtors", uri, &own] {
        assert_eq!(teacher.get(link).await.0, NO, "{link}");
        assert_eq!(admin.get(link).await.0, NO, "{link}");
    }
    let (_, roles) = owner.get("/api/roles").await;
    let role = roles
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "Administrator")
        .unwrap()
        .clone();
    let link = format!("/api/roles/{}", role["id"]);
    let mut wider = role.clone();
    wider["can"]["tolovlar"] = json!(1);
    assert_eq!(owner.send("PUT", &link, wider).await.0, OK);
    // Boshqa filial xodimi: begona pulni ko'rmaydi, faqat ko'rish ruxsati bilan yozolmaydi.
    let (_, list) = admin.get("/api/debtors").await;
    assert_eq!(
        (&list["people"], &admin.get(uri).await.1["total"]),
        (&json!(0), &json!(0))
    );
    assert_eq!(admin.get(&own).await.0, StatusCode::NOT_FOUND);
    assert_eq!(
        admin
            .send("POST", uri, pay(one, 1_000, "kalit-0006"))
            .await
            .0,
        NO
    );
    assert_eq!(owner.send("PUT", &link, role).await.0, OK);
    let uri = format!("/api/groups/{later}/archive");
    let body = json!({"archived": true});
    assert_eq!(owner.send("POST", &uri, body).await.0, OK);
    // Guruh arxivga ketsa ham qarzi ro'yxatda qoladi.
    let uri = format!("/api/groups/{group}/archive");
    let body = json!({"archived": true});
    assert_eq!(owner.send("POST", &uri, body).await.0, OK);
    let (_, list) = owner.get(&format!("/api/debtors?group={group}")).await;
    assert!(find(&list, "Pul Ikki").is_some(), "{list}");
}

/// Chegirma va muzlatish: summa, davomat, qaytish, ruxsatlar.
async fn relief(db: &DatabaseConnection, owner: &mut Browser, s: &Study) {
    // Imkonsiz qiymat: server xatosi emas, tushunarli javob.
    for uri in [
        "/api/receipts?page=18446744073709551615",
        "/api/students?page=9223372036854775807",
        "/api/audit?from=-262143-01-01",
        "/api/receipts?month=-262143-01-01",
        "/api/students?q=%00",
    ] {
        let (status, body) = owner.get(uri).await;
        assert!(status.as_u16() < 500, "{uri} {status} {body}");
    }
    let now = crm::timetable::today();
    let month = now.with_day(1).unwrap();
    let last = month + chrono::Months::new(1) - Days::new(1);
    let before = month - chrono::Months::new(1);
    let mut form = s.group("Yengil", &s.vali, "05:00", "05:30", &s.rooms[1]);
    form["plan"]["days"] = json!([1, 2, 3, 4, 5, 6, 7]);
    let (status, group) = owner.send("POST", "/api/groups", form.clone()).await;
    assert_eq!(status, OK, "{group}");
    let mut kids = vec![];
    for (name, phone, trial) in [
        ("Yengil Bir", "973000001", false),
        ("Yengil Ikki", "973000002", true),
    ] {
        let body = json!({"name": name, "phone": phone, "parent_name": "", "parent_phone": "", "group_id": group, "trial": trial});
        let (status, kid) = owner.send("POST", "/api/students", body).await;
        assert_eq!(status, OK, "{kid}");
        let (_, full) = owner.get(&format!("/api/students/{kid}")).await;
        kids.push((kid.as_i64().unwrap(), full["enrolls"][0]["id"].clone()));
    }
    let ((one, e1), (two, e2)) = (kids[0].clone(), kids[1].clone());
    // Oy boshidan o'qiyotgandek: to'liq oy.
    let sql = format!(
        "UPDATE enroll SET from_day = '{before}' WHERE id = {e1}; UPDATE group_plan SET from_day = '{before}' WHERE group_id = {group}"
    );
    db.execute_unprepared(&sql).await.unwrap();
    let (_, items) = owner.get("/api/lists").await;
    let item = |list: &str| {
        let mut all = items.as_array().unwrap().iter();
        all.find(|i| i["list"] == list).unwrap()["id"].clone()
    };
    let (kind, why) = (item("discounts"), item("pauses"));
    let charge = async |b: &mut Browser| {
        b.get(&format!("/api/students/{one}/money")).await.1[0]["charges"][0].clone()
    };

    // Chegirma.
    let uri = "/api/discounts";
    let give = |percent: bool, value: i64, from: NaiveDate, to: Option<NaiveDate>| json!({"student_id": one, "group_id": group, "kind_id": kind, "percent": percent, "value": value, "from": from, "to": to, "note": ""});
    let next = month + chrono::Months::new(1);
    for (want, body) in [
        (BAD, give(true, 101, month, None)),
        (BAD, give(true, 0, month, None)),
        (BAD, give(true, 10, before, None)),
        (BAD, give(true, 10, next, Some(month))),
        (CONFLICT, give(false, 300_001, month, None)),
    ] {
        let got = owner.send("POST", uri, body.clone()).await;
        assert_eq!(got.0, want, "{body} {}", got.1);
    }
    let mut wrong = give(true, 10, month, None);
    wrong["kind_id"] = why.clone();
    assert_eq!(owner.send("POST", uri, wrong).await.0, BAD);
    let (status, first) = owner.send("POST", uri, give(true, 10, month, None)).await;
    assert_eq!(status, OK, "{first}");
    let c = charge(owner).await;
    assert_eq!(
        (&c["price"], &c["amount"], &c["discount"]),
        (&json!(300_000), &json!(270_000), &json!(30_000)),
        "{c}"
    );
    let again = owner
        .send("POST", uri, give(false, 5_000, next, None))
        .await;
    assert_eq!(again.0, CONFLICT);
    let (_, list) = owner.get(&format!("{uri}?group={group}&over=false")).await;
    assert_eq!(
        (&list["total"], &list["rows"][0]["value"]),
        (&json!(1), &json!(10))
    );
    assert!(list["sum"].as_i64().unwrap() >= 30_000, "{list}");
    // Tugatilsa shu oy qoladi, keyingi oydan boshqasi beriladi. Xato berilgani shu oydan ham olinadi.
    let stop = format!("{uri}/{first}/stop");
    assert_eq!(
        owner.send("POST", &stop, json!({"mistake": false})).await.0,
        OK
    );
    assert_eq!(
        owner.send("POST", &stop, json!({"mistake": false})).await.0,
        CONFLICT
    );
    assert_eq!(charge(owner).await["amount"], 270_000);
    // Yaxlit bo'lmagan narxda ham 100% chegirma hech narsa qoldirmaydi.
    let odd = crm::entity::discount::Model {
        percent: true,
        value: 100,
        ..crm::entity::discount::Entity::find()
            .one(db)
            .await
            .unwrap()
            .unwrap()
    };
    assert_eq!(odd.cut(333_333), 333_333);
    let (status, later) = owner
        .send("POST", uri, give(false, 50_000, next, None))
        .await;
    assert_eq!(status, OK, "{later}");
    assert_eq!(charge(owner).await["amount"], 270_000);
    for id in [&first, &later] {
        let stop = format!("{uri}/{id}/stop");
        assert_eq!(
            owner.send("POST", &stop, json!({"mistake": true})).await.0,
            OK
        );
    }
    let c = charge(owner).await;
    assert_eq!((&c["amount"], &c["discount"]), (&json!(300_000), &json!(0)));
    // To'liq chegirma: qarz ham yo'q. O'tgan oy hisobi tegilmaydi.
    let sql = format!(
        "INSERT INTO charge (student_id, group_id, month, price, lessons, of_lessons, amount, due) VALUES ({one}, {group}, '{before}', 300000, 30, 30, 300000, '{before}')"
    );
    db.execute_unprepared(&sql).await.unwrap();
    let (_, free) = owner
        .send("POST", uri, give(true, 100, month, Some(month)))
        .await;
    let (_, m) = owner.get(&format!("/api/students/{one}/money")).await;
    assert_eq!(
        (&m[0]["charges"][0]["amount"], &m[0]["charges"][1]["amount"]),
        (&json!(0), &json!(300_000)),
        "{m}"
    );
    let stop = format!("{uri}/{free}/stop");
    assert_eq!(
        owner.send("POST", &stop, json!({"mistake": true})).await.0,
        OK
    );

    // Muzlatish.
    let (freeze, trial) = (
        format!("/api/enrolls/{e1}/pause"),
        format!("/api/enrolls/{e2}/pause"),
    );
    let span = |from: NaiveDate, to: NaiveDate| json!({"from": from, "to": to, "kind_id": why});
    let marks = format!("/api/groups/{group}/marks");
    let mark =
        |came: Value| json!({"day": now, "items": [{"enroll_id": e1, "came": came, "reason": ""}]});
    let all = charge(owner).await["of_lessons"].as_i64().unwrap();
    // Shu oyning dars kunlari o'zgarsa (jadval, bayram), hisob darrov yangilanadi, qaytarilsa tiklanadi.
    let probe = owner.send("PUT", &marks, mark(json!("keldi"))).await.0;
    if probe == OK {
        let sql = format!("DELETE FROM mark WHERE enroll_id = {e1}");
        db.execute_unprepared(&sql).await.unwrap();
        let plan = format!("/api/groups/{group}/plan");
        let today = now.weekday().number_from_monday();
        let mut fewer = form["plan"].clone();
        fewer["from"] = json!(now);
        fewer["days"] = json!((1..=7).filter(|d| *d != today).collect::<Vec<_>>());
        let got = owner.send("PUT", &plan, fewer.clone()).await;
        assert_eq!(got.0, OK, "{}", got.1);
        assert!(charge(owner).await["of_lessons"].as_i64().unwrap() < all);
        fewer["days"] = form["plan"]["days"].clone();
        assert_eq!(owner.send("PUT", &plan, fewer).await.0, OK);
        assert_eq!(charge(owner).await["of_lessons"], all);

        let body = json!({"name": "Hisob bayrami", "from": now, "to": now});
        let (status, id) = owner.send("POST", "/api/holidays", body).await;
        // Boshqa sinov darsni bugunga ko'chirgan bo'lsa, bayram qo'yib bo'lmaydi.
        assert!([OK, CONFLICT].contains(&status), "{id}");
        if status == OK {
            assert_eq!(charge(owner).await["of_lessons"], all - 1);
            let back = format!("/api/holidays/{id}/archive");
            let got = owner.send("POST", &back, json!({"archived": true})).await;
            assert_eq!(got.0, OK, "{}", got.1);
            assert_eq!(charge(owner).await["of_lessons"], all);
        }
    }
    for (want, link, body) in [
        (BAD, &freeze, span(before, last)),
        (BAD, &freeze, span(last, month - Days::new(1))),
        (BAD, &freeze, span(now, now + Days::new(200))),
        (CONFLICT, &trial, span(now, last)),
    ] {
        let got = owner.send("POST", link, body.clone()).await;
        assert_eq!(got.0, want, "{body} {}", got.1);
    }
    let dars = owner.send("PUT", &marks, mark(json!("keldi"))).await.0 == OK; // bayram kuni dars yo'q
    if dars {
        assert_eq!(
            owner.send("POST", &freeze, span(now, last)).await.0,
            CONFLICT,
            "kelgan kuni"
        );
        let sql = format!("DELETE FROM mark WHERE enroll_id = {e1}");
        db.execute_unprepared(&sql).await.unwrap();
        // Oldin "kelmadi" deb belgilangan: muzlatilsa belgi olinadi.
        assert_eq!(
            owner.send("PUT", &marks, mark(json!("kelmadi"))).await.0,
            OK
        );
    }
    // Butun oy: pul ham, davomat ham yo'q.
    assert_eq!(owner.send("POST", &freeze, span(month, last)).await.0, OK);
    assert_eq!(
        owner.send("POST", &freeze, span(last, last)).await.0,
        CONFLICT
    );
    let c = charge(owner).await;
    assert_eq!((&c["lessons"], &c["amount"]), (&json!(0), &json!(0)), "{c}");
    assert_eq!(
        owner.send("PUT", &marks, mark(json!("keldi"))).await.0,
        CONFLICT
    );
    let look = format!("/api/groups/{group}/journal?from={now}&to={now}");
    let (_, j) = owner.get(&look).await;
    let ice = |j: &Value| {
        let mut all = j["pupils"].as_array().unwrap().iter();
        all.find(|p| p["enroll_id"] == e1).unwrap()["pauses"].clone()
    };
    assert_eq!(ice(&j)[0]["to"], json!(last), "{j}");
    let left = j["marks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| !m["came"].is_null());
    assert_eq!(left.count(), 0, "{j}");
    let (_, full) = owner.get(&format!("/api/students/{one}")).await;
    let pause = full["enrolls"][0]["pause"]["id"].clone();
    // Yangi oy muzlatilganga hisob ochmaydi, qaytganda ochiladi va muddati o'tib ketgan bo'lmaydi.
    let sql = format!(
        "DELETE FROM charge WHERE group_id = {group}; DELETE FROM setting WHERE key = 'money.month'"
    );
    db.execute_unprepared(&sql).await.unwrap();
    crm::money::new_month(db).await.unwrap();
    assert_eq!(charge(owner).await, Value::Null);
    let end = format!("/api/pauses/{pause}/end");
    assert_eq!(owner.send("POST", &end, json!({})).await.0, OK);
    let c = charge(owner).await;
    let off = {
        let (_, off) = owner.get("/api/holidays").await;
        let day = |v: &Value| v.as_str().unwrap().parse::<NaiveDate>().unwrap();
        let on = |h: &Value, d: NaiveDate| {
            h["archived"] != true && day(&h["from"]) <= d && d <= day(&h["to"])
        };
        let days = now.iter_days().take_while(|d| *d <= last);
        days.filter(|d| off.as_array().unwrap().iter().any(|h| on(h, *d)))
            .count() as i64
    };
    let rest = (last - now).num_days() + 1 - off;
    if rest > 0 {
        assert_eq!(
            (&c["lessons"], &c["of_lessons"]),
            (&json!(rest), &json!(all)),
            "{c}"
        );
        assert!(
            c["due"].as_str().unwrap() >= now.to_string().as_str(),
            "{c}"
        );
    }
    // Bugundan muzlatib, shu kuniyoq qaytarilsa izsiz ketadi. Tugagani qayta tugatilmaydi.
    let gone = owner.send("POST", &end, json!({})).await.0;
    assert_eq!(gone, if now == month { MISSING } else { CONFLICT });
    if now > month {
        let count = "/api/risks";
        assert_eq!(owner.get(count).await.0, OK);
        assert_eq!(owner.send("POST", &freeze, span(now, last)).await.0, OK);
        let (_, full) = owner.get(&format!("/api/students/{one}")).await;
        let end = format!("/api/pauses/{}/end", full["enrolls"][0]["pause"]["id"]);
        assert_eq!(owner.send("POST", &end, json!({})).await.0, OK);
        assert_eq!(owner.send("POST", &end, json!({})).await.0, MISSING);
        assert_eq!(charge(owner).await["lessons"], c["lessons"]);
    }

    // Ruxsatsiz va boshqa filial xodimi.
    let (mut teacher, mut admin) = (s.teacher.clone(), s.admin.clone());
    assert_eq!(teacher.get(uri).await.0, NO);
    for who in [&mut teacher, &mut admin] {
        assert_eq!(
            who.send("POST", uri, give(true, 10, month, None)).await.0,
            NO
        );
        assert_eq!(who.send("POST", &freeze, span(now, last)).await.0, NO);
        assert_eq!(who.send("POST", &end, json!({})).await.0, NO);
        assert_eq!(
            who.send("POST", &stop, json!({"mistake": false})).await.0,
            NO
        );
    }
    let (_, roles) = owner.get("/api/roles").await;
    let mut all = roles.as_array().unwrap().iter();
    let role = all.find(|r| r["name"] == "Administrator").unwrap().clone();
    let link = format!("/api/roles/{}", role["id"]);
    let mut wider = role.clone();
    for area in ["chegirma", "muzlat", "tolovlar", "oquvchilar"] {
        wider["can"][area] = json!(2);
    }
    wider["can"].as_object_mut().unwrap().remove("arxiv");
    assert_eq!(owner.send("PUT", &link, wider).await.0, OK);
    assert_eq!(
        admin.send("POST", uri, give(true, 10, month, None)).await.0,
        MISSING
    );
    assert_eq!(
        admin.send("POST", &freeze, span(now, last)).await.0,
        MISSING
    );
    assert_eq!(
        admin.send("POST", &stop, json!({"mistake": true})).await.0,
        NO,
        "Arxiv kerak"
    );
    assert_eq!(admin.get(uri).await.1["total"], 0);
    assert_eq!(owner.send("PUT", &link, role).await.0, OK);
    assert!(two > 0);
    let uri = format!("/api/groups/{group}/archive");
    assert_eq!(
        owner.send("POST", &uri, json!({"archived": true})).await.0,
        OK
    );
}

async fn journal(db: &DatabaseConnection, apps: &[Router; 2], owner: &mut Browser, s: &Study) {
    let (mut teacher, mut admin) = (s.teacher.clone(), s.admin.clone());
    let today = crm::timetable::today();
    let ago = |n| today - Days::new(n);
    let tomorrow = today + Days::new(1);
    // Ertadan boshqa har kuni dars bor, 10 kundan beri.
    let mut body = s.group("Jurnal", &s.ali, "18:00", "19:00", &s.rooms[0]);
    let off = tomorrow.weekday().number_from_monday();
    body["plan"]["days"] = json!((1..=7).filter(|d| *d != off).collect::<Vec<u32>>());
    let (status, id) = owner.send("POST", "/api/groups", body).await;
    assert_eq!(status, OK, "{id}");
    let mut kids = vec![];
    for (name, phone) in [("Anvar", "939990001"), ("Barno", "939990002")] {
        let body = json!({"name": name, "phone": phone, "parent_name": "", "parent_phone": "", "group_id": id, "trial": false});
        let (status, kid) = owner.send("POST", "/api/students", body).await;
        assert_eq!(status, OK, "{kid}");
        let (_, full) = owner.get(&format!("/api/students/{kid}")).await;
        kids.push((kid, full["enrolls"][0]["id"].clone()));
    }
    for table in ["group_plan", "enroll"] {
        let sql = format!(
            "UPDATE {table} SET from_day = '{}' WHERE group_id = {id}",
            ago(10)
        );
        db.execute_unprepared(&sql).await.unwrap();
    }
    let (anvar, barno) = (kids[0].1.clone(), kids[1].1.clone());
    let marks = format!("/api/groups/{id}/marks");
    let grades = format!("/api/groups/{id}/grades");
    let homework = format!("/api/groups/{id}/homework");
    let view = format!("/api/groups/{id}/journal?from={}&to={today}", ago(5));
    let mark = |day: NaiveDate, who: &Value, came: Value, reason: &str| json!({"day": day, "items": [{"enroll_id": who, "came": came, "reason": reason}]});

    // Kim yozadi va qaysi kunga.
    let ok = mark(today, &anvar, json!("keldi"), "");
    assert_eq!(admin.send("PUT", &marks, ok.clone()).await.0, NO);
    assert_eq!(admin.get(&view).await.0, NO);
    assert_eq!(admin.get("/api/risks").await.0, NO);
    let foreign = format!("/api/groups/{}/marks", s.id_of(owner, "Kimyo").await);
    assert_eq!(teacher.send("PUT", &foreign, ok.clone()).await.0, MISSING);
    for (want, body) in [
        (BAD, mark(tomorrow, &anvar, json!("keldi"), "")),
        (CONFLICT, mark(ago(6), &anvar, json!("keldi"), "")), // dars yo'q kun
        (CONFLICT, mark(ago(11), &anvar, json!("keldi"), "")), // guruhdan oldin
        (CONFLICT, mark(today, &json!(999_999), json!("keldi"), "")),
        (BAD, json!({"day": today, "items": []})),
        (OK, ok),
    ] {
        let got = teacher.send("PUT", &marks, body.clone()).await;
        assert_eq!(got.0, want, "{body} {}", got.1);
    }

    // Birinchi belgi tarixga tushmaydi, tuzatish tushadi. Sabab faqat kelmaganda qoladi.
    let log = "/api/audit?q=Jurnal%20tuzatildi";
    assert_eq!(owner.get(log).await.1["total"], 0);
    let late = mark(today, &anvar, json!("kechikdi"), "avtobus");
    assert_eq!(teacher.send("PUT", &marks, late.clone()).await.0, OK);
    assert_eq!(teacher.send("PUT", &marks, late).await.0, OK);
    assert_eq!(owner.get(log).await.1["total"], 1);
    let (_, j) = teacher.get(&view).await;
    assert_eq!(j["days"].as_array().unwrap().len(), 6, "{j}");
    assert_eq!(j["pupils"][0]["name"], "Anvar");
    let only = &j["marks"][0];
    assert_eq!(
        (&only["came"], &only["reason"]),
        (&json!("kechikdi"), &json!(""))
    );

    // Baho va vazifa.
    let grade = |who: &Value, grade: Value| json!({"day": today, "enroll_id": who, "grade": grade, "remark": " Zo'r "});
    assert_eq!(
        teacher
            .send("PUT", &grades, grade(&anvar, json!(6)))
            .await
            .0,
        BAD
    );
    assert_eq!(
        teacher
            .send("PUT", &grades, grade(&anvar, json!(5)))
            .await
            .0,
        OK
    );
    let away = mark(today, &barno, json!("kelmadi"), "kasal");
    assert_eq!(teacher.send("PUT", &marks, away).await.0, OK);
    assert_eq!(
        teacher
            .send("PUT", &grades, grade(&barno, json!(5)))
            .await
            .0,
        CONFLICT
    );
    // Baho tizimini guruhning o'qituvchisi o'zi almashtiradi, eski baho o'z tizimida qoladi.
    let scale = format!("/api/groups/{id}/scale");
    let to = |n: i32| json!({"scale": n});
    for n in [0, 2, 101] {
        assert_eq!(teacher.send("PUT", &scale, to(n)).await.0, BAD, "{n}");
    }
    let alien = owner
        .send(
            "POST",
            "/api/groups",
            s.group("Begona ball", &s.vali, "04:00", "04:30", &s.rooms[1]),
        )
        .await;
    assert_eq!(alien.0, OK, "{}", alien.1);
    // Davomatni faqat ko'radigan xodim baho tizimini almashtira olmaydi.
    let can = json!({"davomat": 1, "guruhlar": 1});
    let mut looker = hire(apps, owner, "Kuzatuvchi", "971118877", can, &s.here).await;
    assert_eq!(looker.send("PUT", &scale, to(10)).await.0, NO);
    let far = format!("/api/groups/{}/scale", alien.1);
    assert_eq!(teacher.send("PUT", &far, to(10)).await.0, MISSING);
    let gone = format!("/api/groups/{}/archive", alien.1);
    let body = json!({"archived": true});
    assert_eq!(owner.send("POST", &gone, body).await.0, OK);
    assert_eq!(teacher.send("PUT", &scale, to(10)).await.0, OK);
    let (_, list) = teacher.get("/api/groups").await;
    let mut all = list.as_array().unwrap().iter();
    assert_eq!(all.find(|g| g["id"] == id).unwrap()["scale"], 10);
    let mark_of = async |b: &mut Browser| {
        let (_, j) = b.get(&view).await;
        let mut all = j["marks"].as_array().unwrap().iter();
        let m = all.find(|m| m["enroll_id"] == anvar && m["day"] == json!(today));
        let m = m.unwrap();
        (m["grade"].clone(), m["out_of"].clone())
    };
    assert_eq!(mark_of(&mut teacher).await, (json!(5), json!(5)));
    let put = |grade: i32, of: i32| json!({"day": today, "enroll_id": anvar, "grade": grade, "out_of": of, "remark": "Zo'r"});
    for (want, body) in [
        (OK, put(5, 5)),       // izohi tuzatildi, baho o'sha
        (CONFLICT, put(4, 5)), // eskirgan sahifa
        (BAD, put(11, 10)),
        (BAD, put(-1, 10)),
        (OK, put(0, 10)),
        (OK, put(8, 10)),
    ] {
        let got = teacher.send("PUT", &grades, body.clone()).await;
        assert_eq!(got.0, want, "{body} {}", got.1);
    }
    assert_eq!(mark_of(&mut teacher).await, (json!(8), json!(10)));
    assert_eq!(teacher.send("PUT", &scale, to(5)).await.0, OK);
    assert_eq!(teacher.send("PUT", &grades, put(5, 5)).await.0, OK);
    let task = json!({"day": today, "text": " Unit 7 "});
    assert_eq!(teacher.send("PUT", &homework, task).await.0, OK);
    let (_, j) = teacher.get(&view).await;
    assert_eq!(j["days"][5]["homework"], "Unit 7", "{j}");
    let (_, mine) = teacher
        .get(&format!("/api/students/{}/marks", kids[0].0))
        .await;
    assert_eq!(
        (&mine[0]["came"], &mine[0]["grade"], &mine[0]["remark"]),
        (&json!("kechikdi"), &json!(5), &json!("Zo'r"))
    );

    // Ketma-ket qoldirgan ro'yxatga tushadi, bog'lanilsa belgilanadi, kelsa o'zi chiqadi.
    let mine = |v: Value| -> Vec<Value> {
        let rows = v["rows"].as_array().unwrap().iter();
        rows.filter(|r| r["group_id"] == id).cloned().collect()
    };
    assert!(mine(owner.get("/api/risks").await.1).is_empty());
    for (day, came) in [(2, "kelmadi"), (1, "kelmadi"), (3, "keldi")] {
        if day == 3 {
            let rows = mine(teacher.get("/api/risks").await.1);
            assert_eq!(
                (&rows[0]["streak"], &rows[0]["seen"]),
                (&json!(3), &Value::Null)
            );
        }
        let body = mark(ago(day), &barno, json!(came), "");
        assert_eq!(teacher.send("PUT", &marks, body).await.0, OK);
    }
    let rows = mine(teacher.get("/api/risks").await.1);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        (&rows[0]["streak"], &rows[0]["excused"], &rows[0]["seen"]),
        (&json!(3), &json!(1), &json!(ago(3)))
    );
    assert!(rows[0]["contact"].is_null());
    let contact = format!("/api/enrolls/{barno}/contacts");
    let said = json!({"text": "Ertaga keladi"});
    assert_eq!(admin.send("POST", &contact, said.clone()).await.0, MISSING);
    assert_eq!(teacher.send("POST", &contact, said).await.0, OK);
    let rows = mine(owner.get("/api/risks").await.1);
    assert_eq!(rows[0]["contact"]["text"], "Ertaga keladi");
    let limit = |n: u32| json!({"limit": n});
    assert_eq!(
        teacher.send("PUT", "/api/risks/limit", limit(4)).await.0,
        NO
    );
    assert_eq!(owner.send("PUT", "/api/risks/limit", limit(0)).await.0, BAD);
    assert_eq!(owner.send("PUT", "/api/risks/limit", limit(4)).await.0, OK);
    assert!(mine(owner.get("/api/risks").await.1).is_empty());
    assert_eq!(owner.send("PUT", "/api/risks/limit", limit(2)).await.0, OK);
    let came = mark(today, &barno, json!("keldi"), "");
    assert_eq!(teacher.send("PUT", &marks, came).await.0, OK);
    assert!(mine(owner.get("/api/risks").await.1).is_empty());

    // Belgilangan dars ko'chmaydi. Hammasi olib tashlansa ko'chadi.
    let moves = format!("/api/groups/{id}/moves");
    let to = || slot(tomorrow, "18:00", "19:00", &s.rooms[0]);
    let go = || moving(today, to(), false);
    assert_eq!(owner.send("POST", &moves, go()).await.0, CONFLICT);
    let day = format!("/api/schedule?from={today}&to={tomorrow}&group={id}");
    let (_, v) = owner.get(&day).await;
    assert_eq!(
        (&v["lessons"][0]["marked"], &v["lessons"][0]["can_move"]),
        (&json!(true), &json!(false))
    );
    for who in [&anvar, &barno] {
        let none = mark(today, who, Value::Null, "");
        assert_eq!(teacher.send("PUT", &marks, none).await.0, OK);
    }
    let bare = json!({"day": today, "enroll_id": anvar, "grade": null, "remark": ""});
    assert_eq!(teacher.send("PUT", &grades, bare).await.0, OK);
    assert_eq!(owner.send("POST", &moves, go()).await.0, CONFLICT); // vazifa bor
    let task = json!({"day": today, "text": ""});
    assert_eq!(teacher.send("PUT", &homework, task).await.0, OK);

    // Vazifa rasmi: qayta yoziladi, yashirin ma'lumoti qolmaydi, begonaga ko'rinmaydi.
    let shots = format!("/api/groups/{id}/photos?day={today}");
    let file = picture(60, 40);
    assert!(file.windows(7).any(|w| w == b"GPSJOYI"));
    assert_eq!(admin.raw("POST", &shots, file.clone()).await.0, NO);
    for bad in [b"<script>".to_vec(), file[..40].to_vec(), picture(2001, 1)] {
        assert_eq!(teacher.raw("POST", &shots, bad).await.0, BAD);
    }
    let late = format!("/api/groups/{id}/photos?day={tomorrow}");
    assert_eq!(teacher.raw("POST", &late, file.clone()).await.0, BAD);
    let mut photos = vec![];
    for _ in 0..5 {
        let (status, n) = teacher.raw("POST", &shots, file.clone()).await;
        assert_eq!(status, OK);
        photos.push(serde_json::from_slice::<Value>(&n).unwrap());
    }
    let sixth = teacher.raw("POST", &shots, file.clone()).await;
    assert_eq!(sixth.0, CONFLICT);
    let (_, j) = teacher.get(&view).await;
    assert_eq!(j["days"][5]["photos"], json!(photos), "{j}");
    let one = format!("/api/photos/{}", photos[0]);
    let (status, seen) = teacher.raw("GET", &one, vec![]).await;
    assert_eq!((status, &seen[..2]), (OK, &[0xff, 0xd8][..]));
    assert!(!seen.windows(7).any(|w| w == b"GPSJOYI"));
    assert_eq!(admin.raw("GET", &one, vec![]).await.0, NO);
    let nobody = Browser::new(&apps[0], "10.0.0.9");
    assert_eq!(
        nobody.raw("GET", &one, vec![]).await.0,
        StatusCode::UNAUTHORIZED
    );
    // Boshqa o'qituvchining guruhi.
    let own = format!(
        "UPDATE study_group SET teacher_id = (SELECT MIN(id) FROM staff WHERE id <> {0}) WHERE id = {id}",
        s.ali
    );
    db.execute_unprepared(&own).await.unwrap();
    assert_eq!(teacher.raw("GET", &one, vec![]).await.0, MISSING);
    assert_eq!(teacher.raw("DELETE", &one, vec![]).await.0, MISSING);
    let back = format!(
        "UPDATE study_group SET teacher_id = {} WHERE id = {id}",
        s.ali
    );
    db.execute_unprepared(&back).await.unwrap();
    // Rasmi bor dars ko'chmaydi.
    assert_eq!(owner.send("POST", &moves, go()).await.0, CONFLICT);
    for n in &photos {
        let uri = format!("/api/photos/{n}");
        assert_eq!(teacher.raw("DELETE", &uri, vec![]).await.0, OK);
        assert_eq!(teacher.raw("DELETE", &uri, vec![]).await.0, MISSING);
    }

    // Belgi qo'yish va ko'chirish bir vaqtda bo'lsa, bittasi o'tadi.
    let mut second = owner.clone();
    second.app = apps[1].clone();
    for _ in 0..5 {
        let (a, b) = tokio::join!(
            teacher.send("PUT", &marks, mark(today, &anvar, json!("keldi"), "")),
            second.send("POST", &moves, go())
        );
        let mut got = [a.0, b.0];
        got.sort();
        assert_eq!(got, [OK, CONFLICT], "{} {}", a.1, b.1);
        if a.0 == OK {
            let none = mark(today, &anvar, Value::Null, "");
            assert_eq!(teacher.send("PUT", &marks, none).await.0, OK);
        } else {
            let (_, v) = owner.get(&day).await;
            let undo = format!("/api/moves/{}/undo", v["lessons"][0]["moved"]["id"]);
            assert_eq!(owner.send("POST", &undo, json!({})).await.0, OK);
        }
    }
}

async fn family(db: &DatabaseConnection, apps: &[Router; 2], owner: &mut Browser, s: &Study) {
    let (mut teacher, mut admin) = (s.teacher.clone(), s.admin.clone());
    let today = crm::timetable::today();
    let ago = |n| today - Days::new(n);
    let mut group = s.group("Oila", &s.ali, "20:00", "21:00", &s.rooms[0]);
    group["plan"]["days"] = json!([1, 2, 3, 4, 5, 6, 7]);
    let (status, g) = owner.send("POST", "/api/groups", group).await;
    assert_eq!(status, OK, "{g}");
    let mut kids = vec![];
    for (name, phone, parent, group) in [
        ("Nodira", "955550001", "955550009", &g),
        ("Sarvar", "", "955550009", &Value::Null),
        ("Begona", "955550003", "955550008", &g),
    ] {
        let body = json!({"name": name, "phone": phone, "parent_name": "Barno opa", "parent_phone": parent, "group_id": group, "trial": false});
        let (status, kid) = owner.send("POST", "/api/students", body).await;
        assert_eq!(status, OK, "{kid}");
        kids.push(kid);
    }
    for (table, from) in [("group_plan", 10), ("enroll", 5)] {
        let day = ago(from);
        let sql = format!("UPDATE {table} SET from_day = '{day}' WHERE group_id = {g}");
        db.execute_unprepared(&sql).await.unwrap();
    }
    let (_, full) = owner.get(&format!("/api/students/{}", kids[0])).await;
    let nodira = full["enrolls"][0]["id"].clone();
    let body = json!({"day": today, "enroll_id": nodira, "grade": 5, "remark": "Zo'r"});
    let uri = format!("/api/groups/{g}/grades");
    assert_eq!(teacher.send("PUT", &uri, body).await.0, OK);
    let uri = format!("/api/groups/{g}/homework");
    for (day, text) in [
        (today, "Unit 9"),
        (ago(5), "Unit 8"),
        (ago(8), "Hali kelmagan"),
    ] {
        let body = json!({"day": day, "text": text});
        assert_eq!(teacher.send("PUT", &uri, body).await.0, OK);
    }
    let mut shots = vec![];
    for day in [today, ago(8)] {
        let uri = format!("/api/groups/{g}/photos?day={day}");
        let (status, n) = teacher.raw("POST", &uri, picture(9, 9)).await;
        assert_eq!(status, OK);
        shots.push(serde_json::from_slice::<Value>(&n).unwrap());
    }

    // Parolni kim beradi. O'qituvchi emas, telefonlarni ko'rmaydigan ham emas.
    let cabinet = |kid: &Value| format!("/api/students/{kid}/cabinet");
    let (to_parent, to_kid) = (json!({"parent": true}), json!({"parent": false}));
    for b in [&mut teacher, &mut admin] {
        let got = b.send("POST", &cabinet(&kids[0]), to_parent.clone()).await;
        assert_eq!(got.0, NO);
    }
    let none = owner.send("POST", &cabinet(&kids[1]), to_kid.clone()).await;
    assert_eq!(none.0, BAD); // raqami yo'q
    let mut open = async |kid: &Value, form: &Value| {
        let (status, c) = owner.send("POST", &cabinet(kid), form.clone()).await;
        assert_eq!(status, OK, "{c}");
        let mut b = Browser::new(&apps[0], "10.7.0.1");
        let (phone, old) = (
            c["phone"].as_str().unwrap(),
            c["password"].as_str().unwrap(),
        );
        assert_eq!(b.login(phone, old).await, OK);
        // Vaqtinchalik parol bilan hech narsa ko'rinmaydi.
        assert_eq!(b.get(&format!("/api/family/{kid}")).await.0, NO);
        let body = json!({"old": old, "new": PASSWORD});
        assert_eq!(b.send("POST", "/api/me/password", body).await.0, OK);
        b
    };
    let mut parent = open(&kids[0], &to_parent).await;
    let mut own = open(&kids[0], &to_kid).await;
    let mut other = open(&kids[2], &to_parent).await;
    // Kabinetga birinchi kirish tarixga bir martadan tushadi: guruhga xabar shundan boradi.
    let first = crm::entity::audit::Column::What.starts_with("Kabinetga birinchi marta kirdi: ");
    let first = crm::entity::audit::Entity::find().filter(first);
    assert_eq!(first.count(db).await.unwrap(), 3);

    let (_, me) = parent.get("/api/me").await;
    assert_eq!(
        (
            &me["id"],
            &me["name"],
            &me["role"],
            &me["owner"],
            &me["can"]
        ),
        (
            &Value::Null,
            &json!("Barno opa"),
            &json!("Ota-ona"),
            &json!(false),
            &json!({})
        )
    );
    let list = [(&kids[0], "Nodira"), (&kids[1], "Sarvar")];
    let list = list.map(|(id, name)| json!({"id": id, "name": name, "parent": true}));
    assert_eq!(me["kids"], json!(list));
    assert_eq!(own.get("/api/me").await.1["role"], "O'quvchi");

    let view = format!("/api/family/{}", kids[0]);
    let (status, v) = parent.get(&view).await;
    assert_eq!(status, OK, "{v}");
    assert_eq!(
        (&v["marks"][0]["grade"], &v["marks"][0]["remark"]),
        (&json!(5), &json!("Zo'r"))
    );
    assert_eq!(
        (&v["groups"][0]["name"], &v["groups"][0]["teacher"]),
        (&json!("Oila"), &json!("Ali"))
    );
    assert_eq!(v["coming"][0]["day"], json!(today));
    // Guruhga kelishidan oldingi vazifa ko'rinmaydi.
    let texts: Vec<_> = v["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| &t["text"])
        .collect();
    assert_eq!(texts, ["Unit 9", "Unit 8"]);
    assert_eq!(v["tasks"][0]["photos"], json!([shots[0]]));
    // O'qituvchi izohi o'quvchining o'ziga berilmaydi.
    let (_, v) = own.get(&view).await;
    assert_eq!(
        (&v["marks"][0]["grade"], &v["marks"][0]["remark"]),
        (&json!(5), &json!(""))
    );
    // Begona farzand, begona rasm.
    assert_eq!(other.get(&view).await.0, MISSING);
    assert_eq!(
        own.get(&format!("/api/family/{}", kids[1])).await.0,
        MISSING
    );
    assert_eq!(teacher.get(&view).await.0, MISSING);
    // Kabinetda faqat o'ziga yetib borgan va shu farzandi haqidagi xabarlar.
    let parent_phone = parent.get("/api/me").await.1["phone"].clone();
    let sql = format!(
        "INSERT INTO chat (telegram_id, phone, linked_at) VALUES (88001, '{}', '2026-01-01 00:00:00+00:00'), (88002, '900009999', '2026-01-01 00:00:00+00:00')",
        parent_phone.as_str().unwrap()
    );
    db.execute_unprepared(&sql).await.unwrap();
    for (n, (names, to, sent)) in [
        ("Nodira, Sarvar", 88001, true),
        ("Sarvar", 88001, true),
        ("Nodira", 88001, false),
        ("Nodira", 88002, true),
    ]
    .into_iter()
    .enumerate()
    {
        use crm::entity::{letter, letter_to};
        use sea_orm::{ActiveModelTrait, ActiveValue::Set};
        let row = letter::ActiveModel {
            staff_id: Set(1),
            branch_id: Set(None),
            who: Set("Rahbar".into()),
            title: Set("Oila".into()),
            text: Set(format!("{n}-xabar {{ism}}")),
            missed: Set(0),
            at: Set(chrono::Utc::now()),
            album_id: Set(None),
            ..Default::default()
        };
        let row = row.insert(db).await.unwrap();
        let to = letter_to::ActiveModel {
            letter_id: Set(row.id),
            telegram_id: Set(to),
            names: Set(names.into()),
            parent: Set(true),
            sent_at: Set(sent.then(chrono::Utc::now)),
            error: Set("sinov".into()),
            reply: Set(String::new()),
            ..Default::default()
        };
        to.insert(db).await.unwrap();
    }
    let news = format!("{view}/letters");
    let (status, got) = parent.get(&news).await;
    assert_eq!(status, OK, "{got}");
    assert_eq!(got.as_array().unwrap().len(), 1, "{got}");
    assert_eq!(got[0]["text"], "0-xabar Nodira, Sarvar");
    assert_eq!(own.get(&news).await.1, json!([]));
    assert_eq!(other.get(&news).await.0, MISSING);
    let sql = "DELETE FROM letter_to WHERE error = 'sinov'; DELETE FROM letter WHERE title = 'Oila' AND text LIKE '%{ism}'; DELETE FROM chat WHERE telegram_id IN (88001, 88002)";
    db.execute_unprepared(sql).await.unwrap();
    let shot = |n: &Value| format!("/api/family/photos/{n}");
    assert_eq!(parent.raw("GET", &shot(&shots[0]), vec![]).await.0, OK);
    assert_eq!(parent.raw("GET", &shot(&shots[1]), vec![]).await.0, MISSING);
    assert_eq!(
        teacher.raw("GET", &shot(&shots[0]), vec![]).await.0,
        MISSING
    );

    // Xodimlarning hamma manzili ota-onaga yopiq.
    let mine = [
        "/api/me",
        "/api/logout",
        "/api/family",
        "/api/center",
        "/api/login",
        "/api/health",
        "/api/sessions",
        "/api/open/",
    ];
    let api = serde_json::to_value(crm::openapi()).unwrap();
    let mut closed = 0;
    for (path, item) in api["paths"].as_object().unwrap() {
        if mine.iter().any(|m| path.starts_with(m)) {
            continue;
        }
        for method in item.as_object().unwrap().keys() {
            let uri = path.replace("{id}", "1");
            let got = parent.send(&method.to_uppercase(), &uri, json!({})).await.0;
            assert_eq!(got, NO, "{method} {path}");
            closed += 1;
        }
    }
    assert!(closed > 50, "{closed}");
    let (_, all) = owner.get("/api/me/sessions").await;
    let foreign = format!("/api/sessions/{}/end", all[0]["id"]);
    assert_eq!(parent.send("POST", &foreign, json!({})).await.0, MISSING);

    // Yangi parol berilsa, eskisi bilan ochilgan kirish yopiladi.
    let again = owner
        .send("POST", &cabinet(&kids[2]), to_parent.clone())
        .await;
    assert_eq!(again.0, OK);
    assert_eq!(other.get("/api/me").await.0, StatusCode::UNAUTHORIZED);
    // Kartada raqam o'zgarsa, eski raqam egasi shu zahoti ko'rmay qoladi.
    let edit = |phone: &str, parent: &str| json!({"name": "Nodira", "phone": phone, "parent_name": "Barno opa", "parent_phone": parent});
    let uri = format!("/api/students/{}", kids[0]);
    let body = edit("955550001", "955550007");
    assert_eq!(owner.send("PUT", &uri, body).await.0, OK);
    assert_eq!(parent.get(&view).await.0, MISSING);
    assert_eq!(parent.get("/api/me").await.0, OK); // ikkinchi farzandi bor
    let body = edit("955550002", "955550007");
    assert_eq!(owner.send("PUT", &uri, body).await.0, OK);
    assert_eq!(own.get("/api/me").await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(
        own.login("955550001", PASSWORD).await,
        StatusCode::UNAUTHORIZED
    );

    // Ota-ona ishga olinsa, eski kirishi xodim huquqini olmaydi. Farzandi ko'rinaveradi.
    let (_, roles) = owner.get("/api/roles").await;
    let role = roles
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "Administrator");
    let body = json!({"name": "Barno", "phone": "955550009", "role_id": role.unwrap()["id"], "branch_id": s.here, "password": "vaqtincha-1"});
    let barno = owner.send("POST", "/api/staff", body).await;
    assert_eq!(barno.0, OK);
    assert_eq!(parent.get("/api/me").await.0, StatusCode::UNAUTHORIZED);
    let busy = owner.send("POST", &cabinet(&kids[1]), to_parent).await;
    assert_eq!(busy.0, CONFLICT); // xodim parolini bu yerdan almashtirib bo'lmaydi
    assert_eq!(parent.login("955550009", "vaqtincha-1").await, OK);
    let (_, me) = parent.get("/api/me").await;
    assert_eq!(
        (&me["role"], &me["kids"][0]["name"]),
        (&json!("Administrator"), &json!("Sarvar"))
    );
    // Arxivga olinsa, faqat ota-ona. Qaytarilsa, eski ota-ona kirishi yopiladi.
    let uri = format!("/api/staff/{}/archive", barno.1);
    let gone = owner.send("POST", &uri, json!({"archived": true})).await;
    assert_eq!(gone.0, OK, "{}", gone.1);
    assert_eq!(parent.get("/api/me").await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(parent.login("955550009", "vaqtincha-1").await, OK);
    let (_, me) = parent.get("/api/me").await;
    assert_eq!((&me["id"], &me["role"]), (&Value::Null, &json!("Ota-ona")));
    let back = owner.send("POST", &uri, json!({"archived": false})).await;
    assert_eq!(back.0, OK, "{}", back.1);
    assert_eq!(parent.get("/api/me").await.0, StatusCode::UNAUTHORIZED);
    // Serverdan rahbar qilinganda ham.
    let (_, c) = owner.send("POST", &cabinet(&kids[2]), to_kid).await;
    let temp = c["password"].as_str().unwrap();
    assert_eq!(own.login("955550003", temp).await, OK);
    staff::rescue_owner(db, "Begona", "955550003", PASSWORD.into())
        .await
        .unwrap();
    assert_eq!(own.get("/api/me").await.0, StatusCode::UNAUTHORIZED);
    // Ota-onaning kirishi "Kirishlar"da ism bilan ko'rinadi.
    let (status, list) = owner.get("/api/logins?q=955550009").await;
    assert_eq!(status, OK, "{list}");
    assert_eq!(list["rows"][0]["who"], "Barno"); // xodim nomi ustun
    let (_, list) = owner.get("/api/logins?q=955550008").await;
    assert_eq!(list["rows"][0]["who"], "Ota-ona (Begona)");
}

/// Soxta Telegram: har so'rovni yozib boradi, rasmni qaytarib beradi.
#[derive(Clone, Default)]
struct Fake {
    calls: Arc<Mutex<Vec<(String, String)>>>,
    /// Keyingi so'rovga shu javob beriladi
    next: Arc<Mutex<Option<Value>>>,
}
impl Fake {
    async fn start() -> (Self, String) {
        let fake = Self::default();
        let me = fake.clone();
        let api = axum::routing::post(move |uri: axum::http::Uri, body: axum::body::Bytes| {
            let method = uri.path().rsplit('/').next().unwrap().to_owned();
            // Tasodifiy ajratkich olib tashlanadi: ichida qidirilgan raqam chiqib qolishi mumkin.
            let text = String::from_utf8_lossy(&body).into_owned();
            let edge = text.lines().next().unwrap_or_default().to_owned();
            let text = if edge.starts_with("--") {
                text.replace(&edge, "--")
            } else {
                text
            };
            let mut calls = me.calls.lock().unwrap();
            calls.push((method.clone(), text));
            let n = calls.len();
            let answer = me.next.lock().unwrap().take().unwrap_or_else(|| {
                json!({"ok": true, "result": match method.as_str() {
                    "createForumTopic" => json!({"message_thread_id": n + 100}),
                    "sendPhoto" => json!({"photo": [{"file_id": "kichik"}, {"file_id": format!("rasm-{n}")}]}),
                    "sendVideo" => json!({"video": {"file_id": format!("video-{n}"), "thumbnail": {"file_id": "muqova"}}}),
                    "getFile" => json!({"file_path": "photos/1.jpg"}),
                    _ => json!({}),
                }})
            });
            std::future::ready(axum::Json(answer))
        });
        let file = axum::routing::get(|| async { "telegramdagi rasm" });
        let app = Router::new()
            .route("/botTOKEN/{method}", api)
            .route("/file/botTOKEN/photos/1.jpg", file);
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", socket.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        (fake, url)
    }
    fn take(&self, method: &str) -> Vec<String> {
        let calls = std::mem::take(&mut *self.calls.lock().unwrap());
        let own = calls.into_iter().filter(|c| c.0 == method);
        own.map(|c| c.1).collect()
    }
}

/// Tarix, kirish va rasmlar guruhga boradi, har biri o'z topic'iga, bir martadan.
async fn group_chat(db: &DatabaseConnection, owner: &mut Browser, s: &Study) {
    use crm::bot::{Bot, Fail, take_turn};
    let (fake, url) = Fake::start().await;
    let bot = Arc::new(Bot::new(&url, "TOKEN", Some(-100)).unwrap());
    let tick = || bot.tick(db, chrono::TimeDelta::zero());

    // Birinchi marta: topic'lar ochiladi, eski tarix to'kilmaydi. Kutgan rasmlar yuklanadi.
    tick().await.unwrap();
    let calls = fake.calls.lock().unwrap().clone();
    let count = |m: &str| calls.iter().filter(|c| c.0 == m).count();
    assert_eq!((count("createForumTopic"), count("sendMessage")), (9, 0));
    while crm::entity::photo::Entity::find()
        .filter(crm::entity::photo::Column::FileId.is_null())
        .count(db)
        .await
        .unwrap()
        > 0
    {
        tick().await.unwrap();
    }
    fake.take("");

    let body = json!({"name": "Guruhga Xabar", "phone": "966660001", "parent_name": "", "parent_phone": "", "group_id": null, "trial": false});
    let (_, kid) = owner.send("POST", "/api/students", body).await;
    let list = [("guruhlar", 2)]
        .into_iter()
        .collect::<std::collections::BTreeMap<_, _>>();
    let body = json!({"name": "Xabarchi", "note": "", "can": list});
    assert_eq!(owner.send("POST", "/api/roles", body).await.0, OK);
    let mut guest = Browser::new(&owner.app, "10.9.0.1");
    assert_eq!(guest.login("910000000", PASSWORD).await, OK); // Ali
    tick().await.unwrap();
    let said = fake.take("sendMessage");
    assert_eq!(said.len(), 3, "{said:?}");
    let find = |x: &str| {
        said.iter()
            .find(|m| m.contains(x))
            .unwrap_or_else(|| panic!("{x}: {said:?}"))
    };
    let thread = |m: &str| {
        let after = m.split("name=\"message_thread_id\"").nth(1).unwrap();
        after.split("\r\n\r\n").nth(1).unwrap()[..3].to_owned()
    };
    let topics: std::collections::BTreeSet<_> = [
        find("Yangi o'quvchi</b>\n<b>Guruhga Xabar</b>"),
        find("Yangi rol</b>\n<b>Xabarchi</b>"),
        find("Ali"),
    ]
    .iter()
    .map(|m| thread(m))
    .collect();
    assert_eq!(topics.len(), 3, "{said:?}");
    // Yangilanishda qo'shilgan topic ochiladi, eski yozuvlar to'kilmaydi, keyingi to'lov o'sha yerga boradi.
    let sql = "DELETE FROM bot_state WHERE key IN ('topic:-100:pul', 'audit:pul')";
    db.execute_unprepared(sql).await.unwrap();
    fake.take("");
    tick().await.unwrap();
    assert_eq!(fake.take("createForumTopic").len(), 1);
    assert_eq!(fake.take("sendMessage").len(), 0);
    let (_, list) = owner.get("/api/debtors?q=pul%20ikki").await;
    let debt = &list["rows"][0];
    let (_, lists) = owner.get("/api/lists").await;
    let cash = lists
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["key"] == "cash")
        .unwrap();
    let body = json!({"student_id": debt["student_id"], "group_id": debt["group_id"], "amount": 5_000, "method_id": cash["id"], "day": crm::timetable::today(), "note": "", "key": "kalit-guruh"});
    assert_eq!(owner.send("POST", "/api/receipts", body).await.0, OK);
    tick().await.unwrap();
    let paid = fake.take("sendMessage");
    assert!(
        paid.len() == 1
            && paid[0].contains("To'lov qabul qilindi</b>\n<b>Pul Ikki</b>")
            && paid[0].contains("5 000 so'm")
            && (paid[0].contains("Qolgan to'lovi: ") || paid[0].contains("qarzi qolmadi")),
        "{paid:?}"
    );
    let row = crm::entity::bot_state::Entity::find_by_id("topic:-100:pul");
    let row = row.one(db).await.unwrap().unwrap();
    assert_eq!(thread(&paid[0]), row.value.to_string());
    // Kassa yopilishi ham shu topic'ga boradi.
    let (_, tills) = owner.get("/api/tills").await;
    let own = tills
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["branch_id"] == s.here);
    let own = own.unwrap();
    let must = own["must"].as_i64().unwrap();
    let body = json!({"last_id": null, "must": must, "counted": 7_000, "handed": 0, "note": "sinov sababi"});
    let uri = format!("/api/tills/{}/close", s.here);
    assert_eq!(owner.send("POST", &uri, body).await.0, OK);
    tick().await.unwrap();
    let shut = fake.take("sendMessage");
    assert!(
        shut.len() == 1
            && shut[0].contains("Kassa yopildi</b>")
            && shut[0].contains("sinov sababi"),
        "{shut:?}"
    );
    assert_eq!(thread(&shut[0]), row.value.to_string());
    let kind = lists.as_array().unwrap().iter();
    let kind = kind
        .clone()
        .find(|i| i["list"] == "costs" && i["key"].is_null());
    let body = json!({"kind_id": kind.unwrap()["id"], "amount": 9_000, "branch_id": s.here, "cash": true, "day": crm::timetable::today(), "note": "", "key": "guruh-xarajat"});
    assert_eq!(owner.send("POST", "/api/expenses", body).await.0, OK);
    tick().await.unwrap();
    let spent = fake.take("sendMessage");
    assert!(
        spent.len() == 1 && spent[0].contains("Xarajat yozildi</b>"),
        "{spent:?}"
    );
    assert_eq!(thread(&spent[0]), row.value.to_string());
    // Maosh yozuvi boradi, summasi emas.
    let uri = format!("/api/wages/{}/rate", s.vali);
    let body = json!({"kind": "lesson", "value": 43_210});
    assert_eq!(owner.send("PUT", &uri, body).await.0, OK);
    tick().await.unwrap();
    let rate = fake.take("sendMessage");
    assert!(
        rate.len() == 1 && rate[0].contains("Maosh stavkasi</b>") && !rate[0].contains("210"),
        "{rate:?}"
    );
    assert_eq!(thread(&rate[0]), row.value.to_string());
    // Raqam guruhga chiqmaydi.
    assert!(!said.iter().any(|m| m.contains("966660001")), "{said:?}");
    tick().await.unwrap();
    assert_eq!(fake.take("sendMessage").len(), 0);
    // Notanish raqamdan ko'p urinish: bitta xabar, raqamsiz.
    let mut thief = Browser::new(&owner.app, "10.9.0.2");
    while thief.login("966669999", "notogri-parol").await != StatusCode::TOO_MANY_REQUESTS {}
    thief.login("966669999", "notogri-parol").await;
    tick().await.unwrap();
    let said = fake.take("sendMessage");
    assert!(
        said.len() == 1 && said[0].matches("Noma'lum raqam").count() == 1,
        "{said:?}"
    );
    assert!(!said[0].contains("966669999"), "{said:?}");

    // Telegram javob bermasa, xabar yo'qolmaydi, keyin bir marta boradi.
    let uri = format!("/api/students/{kid}/archive");
    assert_eq!(
        owner.send("POST", &uri, json!({"archived": true})).await.0,
        OK
    );
    let wait = json!({"ok": false, "error_code": 429, "description": "Too Many Requests", "parameters": {"retry_after": 7}});
    *fake.next.lock().unwrap() = Some(wait);
    assert!(matches!(tick().await, Err(Fail::Wait(7))));
    fake.take("");
    tick().await.unwrap();
    assert_eq!(fake.take("sendMessage").len(), 1);
    // Topic qo'lda o'chirilgan bo'lsa, yangisi ochiladi.
    assert_eq!(
        owner.send("POST", &uri, json!({"archived": false})).await.0,
        OK
    );
    let gone = json!({"ok": false, "error_code": 400, "description": "Bad Request: message thread not found"});
    *fake.next.lock().unwrap() = Some(gone);
    assert!(matches!(tick().await, Err(Fail::Refused(_))));
    fake.take("");
    tick().await.unwrap();
    let calls = fake.calls.lock().unwrap().clone();
    let names: Vec<_> = calls.iter().map(|c| c.0.as_str()).collect();
    assert_eq!(names, ["createForumTopic", "sendMessage"]);

    // Rasm: guruhga yuklanadi, bazada faqat file_id qoladi, saytda Telegram'dan ko'rinadi.
    let group = s.id_of(owner, "Oila").await;
    let day = crm::timetable::today();
    let uri = format!("/api/groups/{group}/photos?day={day}");
    let (status, id) = owner.raw("POST", &uri, picture(9, 9)).await;
    assert_eq!(status, OK);
    let id: i64 = serde_json::from_slice(&id).unwrap();
    let uri = format!("/api/photos/{id}");
    let (status, before) = owner.raw("GET", &uri, vec![]).await;
    assert_eq!((status, &before[..2]), (OK, &b"\xff\xd8"[..]));
    fake.take("");
    tick().await.unwrap();
    let sent = fake.take("sendPhoto");
    assert!(
        sent.len() == 1 && sent[0].contains("Oila"),
        "{}",
        sent.len()
    );
    let row = crm::entity::photo::Entity::find_by_id(id)
        .one(db)
        .await
        .unwrap()
        .unwrap();
    assert!(row.bytes.is_empty() && row.file_id.unwrap().starts_with("rasm-"));
    // Bot sozlanmagan nusxa buzilmaydi, aniq xato aytadi.
    assert_eq!(
        owner.raw("GET", &uri, vec![]).await.0,
        StatusCode::BAD_GATEWAY
    );
    let mut with_bot = owner.clone();
    with_bot.app = router(AppState {
        db: db.clone(),
        webhook_secret: "sir".into(),
        behind_proxy: true,
        bot: Some(bot.clone()),
        site_key: None,
    });
    let (status, got) = with_bot.raw("GET", &uri, vec![]).await;
    assert_eq!((status, got.as_slice()), (OK, &b"telegramdagi rasm"[..]));

    // /backup: nusxa so'raladi, faqat guruh admini va rahbar uchun.
    let store = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut with_store = Bot::new(&url, "TOKEN", Some(-100)).unwrap();
    with_store.backup = store.local_addr().unwrap().to_string();
    let app = router(AppState {
        db: db.clone(),
        webhook_secret: "sir".into(),
        behind_proxy: true,
        bot: Some(Arc::new(with_store)),
        site_key: None,
    });
    let asked = Arc::new(Mutex::new(vec![]));
    let list = asked.clone();
    tokio::spawn(async move {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        loop {
            let mut link = BufReader::new(store.accept().await.unwrap().0);
            let mut line = String::new();
            link.read_line(&mut line).await.unwrap();
            list.lock().unwrap().push(line);
            link.write_all(b"ok\n").await.unwrap();
        }
    });
    let write = async |id: i64, chat: i64, text: &str, status: &str| {
        fake.take("");
        let member = json!({"ok": true, "result": {"status": status}});
        *fake.next.lock().unwrap() = Some(member);
        let kind = if chat < 0 { "supergroup" } else { "private" };
        let body = json!({"update_id": id, "message": {"message_id": 55, "message_thread_id": 9, "is_topic_message": chat < 0,
            "chat": {"id": chat, "type": kind}, "from": {"id": 77}, "text": text}});
        let got = Browser::new(&app, "10.0.0.9")
            .send_from("sir", "POST", "/api/telegram/webhook", body)
            .await;
        assert_eq!(got, (OK, Value::Null));
        for _ in 0..100 {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            let calls = fake.calls.lock().unwrap();
            if let Some(c) = calls.iter().find(|c| c.0 == "sendMessage") {
                return c.1.clone();
            }
        }
        panic!("javob kelmadi: {text}");
    };
    let said = write(9001, -100, "/backup@hope_bot", "administrator").await;
    assert!(said.contains("Nusxa olinyapti"), "{said}");
    assert!(said.contains("\"message_id\":55"), "{said}");
    assert_eq!(*asked.lock().unwrap(), ["-100 55 9\n"]);
    for (id, chat) in [(9002, -100), (9003, 77)] {
        let said = write(id, chat, "/backup", "member").await;
        assert!(said.contains("faqat rahbar"), "{said}");
    }
    // Rahbar guruhda admin bo'lmasa ham oladi. Boshqa guruhda buyruq umuman ishlamaydi.
    let sql = "INSERT INTO chat (telegram_id, phone, linked_at) SELECT 77, a.phone, a.created_at FROM account a JOIN staff s ON s.account_id = a.id JOIN role r ON r.id = s.role_id WHERE r.key = 'owner' LIMIT 1";
    db.execute_unprepared(sql).await.unwrap();
    let said = write(9004, 77, "/backup", "left").await;
    assert!(said.contains("Nusxa olinyapti"), "{said}");
    db.execute_unprepared("DELETE FROM chat WHERE telegram_id = 77")
        .await
        .unwrap();
    let body = json!({"update_id": 9005, "message": {"message_id": 1, "chat": {"id": -200, "type": "supergroup"}, "from": {"id": 77}, "text": "/backup"}});
    let got = Browser::new(&app, "10.0.0.9")
        .send_from("sir", "POST", "/api/telegram/webhook", body)
        .await;
    assert_eq!(got, (OK, Value::Null));
    assert_eq!(asked.lock().unwrap().len(), 2);
    fake.next.lock().unwrap().take();
    fake.take("");

    // Ikki nusxadan bittasi yuboradi.
    for turn in [crm::bot::GROUP_TURN, crm::bot::PEOPLE_TURN] {
        assert!(take_turn(db, turn).await.unwrap());
        assert!(!take_turn(db, turn).await.unwrap());
    }
}

/// Ota-ona raqamini yuboradi, keyin davomat, baho va vazifa o'zi keladi.
async fn parents_bot(db: &DatabaseConnection, owner: &mut Browser, s: &Study) {
    use crm::{bot::Bot, entity::message, notice};
    let sql =
        "UPDATE student SET phone = '955550001', parent_phone = '955550009' WHERE name = 'Nodira'";
    db.execute_unprepared(sql).await.unwrap();
    let app = owner.app.clone();
    let update = std::cell::Cell::new(1000);
    // Bot javobining matni. Telegram so'rovga qaytgan javobni o'zi yuboradi.
    let write = async |chat: i64, more: Value| {
        update.set(update.get() + 1);
        let kind = if chat < 0 { "supergroup" } else { "private" };
        let mut m = json!({"message_id": 1, "date": 1, "chat": {"id": chat, "type": kind}, "from": {"id": 77}});
        if chat > 0 {
            m["from"]["id"] = json!(chat);
        }
        for (k, v) in more.as_object().unwrap() {
            m[k] = v.clone();
        }
        let body = json!({"update_id": update.get(), "message": m});
        let (status, got) = Browser::new(&app, "10.0.0.9")
            .send_from("sir", "POST", "/api/telegram/webhook", body)
            .await;
        assert_eq!(status, OK);
        got
    };
    let share = async |chat: i64, phone: &str| {
        let contact = json!({"phone_number": phone, "first_name": "A", "user_id": chat});
        write(chat, json!({"contact": contact})).await["text"].to_string()
    };
    let start = json!({"text": "/start"});
    let got = write(501, start.clone()).await;
    assert_eq!(
        got["reply_markup"]["keyboard"][0][0]["request_contact"],
        true
    );
    // Guruhda faqat uning raqamini aytadi, oddiy gapga javob bermaydi.
    let got = write(-100500, json!({"text": "/start@hope_bot"})).await;
    assert!(got["text"].as_str().unwrap().contains("-100500"), "{got}");
    assert_eq!(write(-100500, json!({"text": "salom"})).await, Value::Null);
    // Boshqa odamning kontakti bilan ulanib bo'lmaydi.
    let stolen =
        json!({"contact": {"phone_number": "998955550009", "first_name": "A", "user_id": 9}});
    let got = write(501, stolen).await["text"].to_string();
    assert!(got.contains("boshqa odamning raqami"), "{got}");
    // 9 xonali chet el raqami bizning raqam deb olinmaydi.
    for foreign in ["+79001234567", "955550009", "+955550009"] {
        assert!(share(501, foreign).await.contains("+998"), "{foreign}");
    }
    // Otasi va onasi bitta raqamdan ikkita Telegram'da, o'quvchining o'zi, begona ota-ona, notanish odam.
    for chat in [501, 502] {
        let got = share(chat, "+998955550009").await;
        assert!(got.contains("Nodira, Sarvar"), "{got}");
    }
    assert!(share(503, "998955550001").await.contains("Ulandi"));
    assert!(share(504, "998955550008").await.contains("Begona"));
    assert!(share(505, "998977777777").await.contains("topilmadi"));
    assert!(
        write(502, start.clone()).await["text"]
            .to_string()
            .contains("Nodira")
    );

    // Kim ulangani o'quvchi kartasida ko'rinadi.
    for (name, own) in [("Nodira", true), ("Begona", false)] {
        let (_, page) = owner.get(&format!("/api/students?q={name}")).await;
        let row = &page["rows"][0];
        assert_eq!(
            (&row["bot"], &row["parent_bot"]),
            (&json!(own), &json!(true))
        );
    }
    // Tugmalar har kimga o'ziniki: mehmonga faqat markaz haqida.
    let press = async |chat: i64, button: &str| {
        let got = write(chat, json!({"text": button})).await;
        (
            got["text"].as_str().unwrap().to_owned(),
            got["reply_markup"].to_string(),
        )
    };
    let body = json!({"name": "Botdagi kurs", "note": "", "price": 300000});
    assert_eq!(owner.send("POST", "/api/courses", body).await.0, OK);
    let (text, keys) = press(599, "ℹ️ Markaz haqida").await;
    assert!(
        text.contains("Botdagi kurs, oyiga 300 000 so'm") && keys.contains("request_contact"),
        "{text} {keys}"
    );
    let (text, keys) = press(505, "✅ Davomat").await;
    assert!(
        text.contains("topilmadi") && !keys.contains("Davomat"),
        "{text}"
    );
    let (text, keys) = press(501, "📅 Dars jadvali").await;
    assert!(
        text.contains("Nodira") && text.contains("20:00–21:00, Oila"),
        "{text}"
    );
    assert!(text.contains("Sarvar") && !text.contains("Begona") && keys.contains("Davomat"));
    // Izoh ota-onaga ko'rinadi, o'quvchining o'ziga yo'q.
    let (text, _) = press(501, "⭐ Baholar").await;
    assert!(
        text.contains(": 5, Oila") && text.contains("Zo'r"),
        "{text}"
    );
    let (text, _) = press(503, "⭐ Baholar").await;
    assert!(
        text.contains(": 5, Oila") && !text.contains("Zo'r"),
        "{text}"
    );
    // Qarz faqat ota-onaga ko'rinadi, o'quvchi tugma nomini yozsa ham bilmaydi.
    let debt = "INSERT INTO charge (student_id, group_id, month, price, lessons, of_lessons, amount, discount, due) \
        SELECT s.id, g.id, '2020-01-01', 123000, 1, 1, 123000, 0, '2020-01-10' FROM student s, study_group g WHERE s.name = 'Nodira' AND g.name = 'Oila'";
    db.execute_unprepared(debt).await.unwrap();
    let (text, keys) = press(501, "💰 To'lov").await;
    assert!(
        text.contains("Nodira") && text.contains("123 000 so'm, muddati o'tgan"),
        "{text}"
    );
    assert!(keys.contains("To'lov"), "{keys}");
    let (text, keys) = press(503, "💰 To'lov").await;
    assert!(
        !text.contains("so'm") && !keys.contains("To'lov"),
        "{text} {keys}"
    );
    let kid = student_id(db, "Nodira").await;
    for (phone, sees) in [("955550009", true), ("955550001", false)] {
        let kids = crm::family::kids(db, phone).await.unwrap();
        let kid = kids.iter().find(|k| k.id == kid).unwrap();
        let money = crm::family::view(db, kid).await.unwrap().money;
        assert_eq!(money.iter().any(|m| m.debt == 123_000), sees, "{phone}");
    }
    let sql = "DELETE FROM charge WHERE month = '2020-01-01'";
    db.execute_unprepared(sql).await.unwrap();
    let (text, _) = press(501, "📝 Uyga vazifa").await;
    assert!(
        text.contains("Unit 9") && text.contains("rasmi bor"),
        "{text}"
    );
    assert!(!text.contains("Hali kelmagan"), "{text}");
    // Xodim darslarini ko'radi, ota-ona bu tugma nomini yozsa ham ko'rmaydi.
    assert!(share(506, "998910000000").await.contains("Ulandi")); // Ali, o'qituvchi
    let (text, keys) = press(506, "📋 Bugungi darslar").await;
    assert!(
        text.contains("Oila") && keys.contains("Bugungi darslar"),
        "{text}"
    );
    // Kunning hisobi: nechta dars belgilangan va kim kelmagan.
    let day = crm::timetable::today();
    let kid = "(SELECT id FROM enroll WHERE to_day IS NULL AND student_id = (SELECT id FROM student WHERE name = 'Nodira'))";
    let set = |came: &str, why: &str| {
        format!(
            "UPDATE mark SET came = '{came}', reason = '{why}' WHERE day = '{day}' AND enroll_id IN {kid}"
        )
    };
    db.execute_unprepared(&set("kelmadi", "kasal"))
        .await
        .unwrap();
    let (text, _) = press(506, "Bugungi darslar").await;
    assert!(
        text.contains("Kelmaganlar: 1") && text.contains("Nodira, Oila (kasal)"),
        "{text}"
    );
    db.execute_unprepared(&set("keldi", "")).await.unwrap();
    let (text, _) = press(506, "Bugungi darslar").await;
    assert!(
        !text.contains("Kelmaganlar")
            && text.contains("tasi keldi")
            && text.contains("tasida davomat belgilangan"),
        "{text}"
    );
    // Dars tugagan, davomat esa yo'q: ajralib turadi.
    let marks = crm::entity::mark::Entity::find()
        .filter(crm::entity::mark::Column::Day.eq(day))
        .all(db)
        .await
        .unwrap();
    for sql in [
        format!("UPDATE mark SET came = NULL WHERE day = '{day}'"),
        "UPDATE group_plan SET start = '00:00', \"end\" = '00:00' WHERE start = '20:00'".into(),
        format!(
            "UPDATE lesson SET start = '00:00', \"end\" = '00:00' WHERE start = '20:00' AND day = '{day}'"
        ),
    ] {
        db.execute_unprepared(&sql).await.unwrap();
    }
    let (text, _) = press(506, "Bugungi darslar").await;
    assert!(
        text.contains("davomat belgilanmagan") && text.contains("tugagan, lekin davomat"),
        "{text}"
    );
    for table in ["group_plan", "lesson"] {
        let sql =
            format!("UPDATE {table} SET start = '20:00', \"end\" = '21:00' WHERE start = '00:00'");
        db.execute_unprepared(&sql).await.unwrap();
    }
    for m in marks {
        use sea_orm::{ActiveModelTrait, IntoActiveModel};
        m.into_active_model().reset_all().update(db).await.unwrap();
    }
    // Belgisiz kelsa ham taniydi. Roli jadvalni ko'rmasa, botda ham ko'rmaydi.
    assert!(press(506, "Bugungi darslar").await.0.contains("Oila"));
    let role = "(SELECT role_id FROM staff WHERE name = 'Ali')";
    let old = crm::entity::role::Entity::find().all(db).await.unwrap();
    let sql = format!("UPDATE role SET can = '{{}}' WHERE id = {role}");
    db.execute_unprepared(&sql).await.unwrap();
    let (text, keys) = press(506, "📋 Bugungi darslar").await;
    assert!(
        !text.contains("Oila") && !keys.contains("Bugungi darslar"),
        "{text}"
    );
    for r in old {
        let sql = format!("UPDATE role SET can = '{}' WHERE id = {}", r.can, r.id);
        db.execute_unprepared(&sql).await.unwrap();
    }
    let (text, _) = press(503, "📋 Bugungi darslar").await;
    assert!(!text.contains("20:00"), "{text}");

    let (fake, url) = Fake::start().await;
    let bot = Bot::new(&url, "TOKEN", Some(-100)).unwrap();
    let after = async |minutes: i64| {
        let now = chrono::Utc::now() + chrono::Duration::minutes(minutes);
        notice::tick(db, &bot, now).await
    };
    // Kimga nima ketgani
    let sent = || {
        let calls = std::mem::take(&mut *fake.calls.lock().unwrap());
        let part = |body: &str, name: &str| {
            let after = body.split(&format!("name=\"{name}\"")).nth(1)?;
            let value = after.split("\r\n\r\n").nth(1)?;
            Some(value.split("\r\n--").next()?.to_owned())
        };
        let one = |(method, body): &(String, String)| {
            let text = ["text", "caption", "media"]
                .iter()
                .find_map(|n| part(body, n));
            let to: i64 = part(body, "chat_id").unwrap().parse().unwrap();
            (to, method.clone(), text.unwrap())
        };
        let mut list: Vec<_> = calls.iter().map(one).collect();
        list.sort();
        list
    };
    let to = |list: &[(i64, String, String)]| list.iter().map(|m| m.0).collect::<Vec<_>>();

    let g = s.id_of(owner, "Oila").await;
    let today = crm::timetable::today();
    let (_, j) = owner
        .get(&format!("/api/groups/{g}/journal?from={today}&to={today}"))
        .await;
    let who = |name: &str| {
        let all = j["pupils"].as_array().unwrap();
        all.iter().find(|p| p["name"] == name).unwrap().clone()
    };
    let (nodira, begona) = (who("Nodira"), who("Begona"));
    let mut mark = async |items: Value, day: NaiveDate| {
        let body = json!({"day": day, "items": items});
        let uri = format!("/api/groups/{g}/marks");
        assert_eq!(owner.send("PUT", &uri, body).await.0, OK);
    };
    let item = |p: &Value, came: Value, reason: &str| json!({"enroll_id": p["enroll_id"], "came": came, "reason": reason});

    // Adashib bosilgani bir daqiqa ichida tuzatilsa, ota-ona bilmaydi. O'quvchining o'ziga davomat bormaydi.
    mark(json!([item(&nodira, json!("kelmadi"), "")]), today).await;
    after(0).await.unwrap();
    assert_eq!(sent(), []);
    mark(
        json!([
            item(&nodira, json!("keldi"), ""),
            item(&begona, json!("kelmadi"), "kasal")
        ]),
        today,
    )
    .await;
    after(2).await.unwrap();
    let got = sent();
    assert_eq!(to(&got), [501, 502, 504], "{got:?}");
    assert!(
        got[0].2.contains("Farzandingiz Nodira darsga keldi") && !got[0].2.contains("Tuzatildi")
    );
    assert!(
        got[2].2.contains("Farzandingiz Begona darsga kelmadi</b>"),
        "{got:?}"
    );
    assert!(got[2].2.contains("Sababi: kasal"), "{got:?}");
    for part in ["Oila", ", soat 20:00"] {
        assert!(got[0].2.contains(part), "{part}: {got:?}");
    }
    // Ota-onaga qisqa yoziladi: sarlavha, dars va kerak bo'lsa sababi.
    for part in ["O'qituvchi: ", "Shu oyda", "Keyingi dars"] {
        assert!(!got[0].2.contains(part), "{part}: {got:?}");
    }
    after(3).await.unwrap();
    assert_eq!(sent(), []);
    // Hech narsa o'zgarmagan bo'lsa, xabar qayta bormaydi.
    let again = "UPDATE message SET sent_at = NULL WHERE kind = 'davomat'";
    db.execute_unprepared(again).await.unwrap();
    after(3 * 24 * 60).await.unwrap();
    assert_eq!(sent(), []);
    // Yuborilgandan keyin tuzatildi. O'zgarmagani takror bormaydi.
    mark(
        json!([
            item(&nodira, json!("kechikdi"), ""),
            item(&begona, json!("kelmadi"), "kasal")
        ]),
        today,
    )
    .await;
    after(2).await.unwrap();
    let got = sent();
    assert_eq!(to(&got), [501, 502], "{got:?}");
    assert!(got[0].2.contains("Tuzatildi") && got[0].2.contains("kechikib"));
    // Belgi olib tashlansa, oldin xabar olganga aytiladi, olmaganga aytilmaydi.
    mark(json!([item(&begona, Value::Null, "")]), today).await;
    after(2).await.unwrap();
    let got = sent();
    assert!(
        to(&got) == [504] && got[0].2.contains("xabarini hisobga olmang"),
        "{got:?}"
    );
    // Eski kunni to'ldirish hech kimga xabar bermaydi.
    mark(
        json!([item(&nodira, json!("keldi"), "")]),
        today - Days::new(4),
    )
    .await;
    after(9).await.unwrap();
    assert_eq!(sent(), []);

    // Baho, izoh, vazifa va rasmlar bitta xabarda. Izohni o'quvchi ko'rmaydi.
    let body = json!({"day": today, "enroll_id": nodira["enroll_id"], "grade": 4, "remark": "Ko'proq o'qisin"});
    let uri = format!("/api/groups/{g}/grades");
    assert_eq!(owner.send("PUT", &uri, body).await.0, OK);
    let body = json!({"day": today, "text": "Unit 10"});
    let uri = format!("/api/groups/{g}/homework");
    assert_eq!(owner.send("PUT", &uri, body).await.0, OK);
    after(4).await.unwrap();
    assert_eq!(sent(), []);
    after(6).await.unwrap();
    let got = sent();
    assert_eq!(to(&got), [501, 502, 503, 504], "{got:?}");
    // Darsda oldingi testdan 2 ta rasm bor: albom bo'lib, file_id bilan ketadi.
    assert!(
        got.iter()
            .all(|m| m.1 == "sendMediaGroup" && m.2.contains("rasm-") && m.2.contains("Unit 10")),
        "{got:?}"
    );
    assert!(got[0].2.contains("Baho: 4") && got[0].2.contains("Ko'proq o'qisin"));
    assert!(got[2].2.contains("Baho: 4") && !got[2].2.contains("Ko'proq o'qisin"));
    assert!(!got[3].2.contains("Baho"));

    // Bittasi botni to'xtatgan: qolganlari kutib qolmaydi, unga boshqa yozilmaydi, qaytsa yana boradi.
    let homework = async |owner: &mut Browser, text: &str| {
        let body = json!({"day": today, "text": text});
        let uri = format!("/api/groups/{g}/homework");
        assert_eq!(owner.send("PUT", &uri, body).await.0, OK);
    };
    homework(owner, "Unit 11").await;
    let gone = json!({"ok": false, "error_code": 403, "description": "Forbidden: bot was blocked by the user"});
    *fake.next.lock().unwrap() = Some(gone);
    after(6).await.unwrap();
    assert_eq!(sent().len(), 4);
    let failed = message::Entity::find().filter(message::Column::Error.ne(""));
    let failed = failed.all(db).await.unwrap();
    assert_eq!(failed.len(), 1);
    let off = failed[0].telegram_id;
    homework(owner, "Unit 12").await;
    after(6).await.unwrap();
    let got = to(&sent());
    assert!(got.len() == 3 && !got.contains(&off), "{got:?}");
    write(off, json!({"text": "salom"})).await;
    // Telegram kutishni so'rasa, hech biri yo'qolmaydi.
    homework(owner, "Unit 13").await;
    // Ishchi shu vaqtgacha uxlaydi, hammasi ketgach esa uyg'otadigan ish qolmaydi.
    let next = async || notice::waiting(db).await.unwrap();
    let left = next().await.unwrap() - chrono::Utc::now();
    assert!((4..=5).contains(&left.num_minutes()), "{left}");
    let wait = json!({"ok": false, "error_code": 429, "description": "Too Many Requests", "parameters": {"retry_after": 7}});
    *fake.next.lock().unwrap() = Some(wait);
    assert!(after(6).await.is_err());
    sent();
    after(6).await.unwrap();
    assert_eq!(to(&sent()), [501, 502, 503, 504]);
    assert_eq!(next().await, None);

    // Navbatda turganda raqam almashdi: eski egasiga bormaydi.
    homework(owner, "Unit 14").await;
    let sql = "UPDATE student SET parent_phone = '955550007' WHERE name = 'Begona'";
    db.execute_unprepared(sql).await.unwrap();
    after(6).await.unwrap();
    assert_eq!(to(&sent()), [501, 502, 503]);

    // Darsdan bir soat oldin eslatma: bir marta, faqat haqiqatan bo'ladigan darsga.
    let at = |day: NaiveDate, time: &str| {
        let local = format!("{day}T{time}:00+05:00");
        local.parse::<chrono::DateTime<chrono::Utc>>().unwrap()
    };
    let remind = async |day: NaiveDate, time: &str| {
        notice::remind(db, &bot, at(day, time)).await.unwrap();
        let mut got = sent();
        got.retain(|m| m.2.contains("Oila"));
        got
    };
    let day = |n| today + Days::new(n);
    assert_eq!(remind(today, "18:55").await, []);
    let got = remind(today, "19:05").await;
    assert_eq!(to(&got), [501, 502, 503], "{got:?}");
    assert!(
        got[0].2.contains("Bugun soat 20:00 da dars bor") && got[0].2.contains("Nodira"),
        "{got:?}"
    );
    // Ota-onaga "farzandingiz" deyiladi, o'quvchining o'ziga yo'q.
    let kid = got.iter().map(|m| m.2.contains("Farzand"));
    assert_eq!(kid.collect::<Vec<_>>(), [true, true, false], "{got:?}");
    assert_eq!(remind(today, "19:06").await, []);
    // Kechikib uyg'ongan bot boshlangan darsni eslatmaydi.
    assert_eq!(remind(day(1), "20:00").await, []);
    // Ko'chirilgan dars eski vaqtida emas, yangisida eslatiladi. Telegram band bo'lsa keyin boradi.
    let body = moving(day(2), slot(day(2), "21:30", "22:30", &s.rooms[0]), false);
    let uri = format!("/api/groups/{g}/moves");
    let (status, got) = owner.send("POST", &uri, body).await;
    assert_eq!(status, OK, "{got}");
    assert_eq!(remind(day(2), "19:30").await, []);
    let wait =
        json!({"ok": false, "description": "Too Many Requests", "parameters": {"retry_after": 7}});
    *fake.next.lock().unwrap() = Some(wait);
    let busy = notice::remind(db, &bot, at(day(2), "21:00")).await;
    assert!(busy.is_err());
    sent();
    let got = remind(day(2), "21:01").await;
    assert_eq!(to(&got), [501, 502, 503], "{got:?}");
    assert!(got[0].2.contains("21:30"), "{got:?}");
    // Davomat belgilanmasa, dars tugagach o'qituvchiga bir marta eslatiladi.
    let unmarked = async |day: NaiveDate, time: &str| {
        notice::unmarked(db, &bot, at(day, time)).await.unwrap();
        let mut got = sent();
        got.retain(|m| m.2.contains("Oila"));
        got
    };
    assert_eq!(unmarked(day(1), "21:05").await, []);
    let got = unmarked(day(1), "21:10").await;
    assert_eq!(to(&got), [506], "{got:?}");
    assert!(got[0].2.contains("belgilanmagan"), "{got:?}");
    assert_eq!(unmarked(day(1), "21:11").await, []);
    // Bot uzoq o'chib tursa, eskisini eslatmaydi. Belgilangan darsga ham bormaydi.
    assert_eq!(unmarked(day(2), "23:31").await, []);
    assert_eq!(unmarked(today, "21:15").await, []);
    // Bayramda dars yo'q.
    let body = json!({"name": "Sinov bayrami", "from": day(3), "to": day(3)});
    let (status, holiday) = owner.send("POST", "/api/holidays", body).await;
    assert_eq!(status, OK, "{holiday}");
    assert_eq!(remind(day(3), "19:30").await, []);

    // Guruhda botga ruxsat berilsa, ochilmay qolgan topic'larga yana uriniladi, ochilgani qoladi.
    let sql = "UPDATE bot_state SET value = 0 WHERE key = 'topic:-100:xato'";
    db.execute_unprepared(sql).await.unwrap();
    let body = json!({"update_id": 5000, "my_chat_member": {"chat": {"id": -100, "type": "supergroup"}, "new_chat_member": {"status": "administrator"}}});
    let got = Browser::new(&app, "10.0.0.9")
        .send_from("sir", "POST", "/api/telegram/webhook", body)
        .await;
    assert_eq!(got.0, OK);
    for (key, open) in [("topic:-100:xato", false), ("topic:-100:rasm", true)] {
        let row = crm::entity::bot_state::Entity::find_by_id(key.to_owned());
        assert_eq!(row.one(db).await.unwrap().is_some(), open, "{key}");
    }
}

/// Kabinet Telegram ichida: raqamini botga ulagan odam parolsiz kiradi.
/// Xodim xabar yozadi, bot yetkazadi, ota-onaning javobi unga qaytadi.
async fn letters(db: &DatabaseConnection, owner: &mut Browser, s: &Study) {
    use crm::{bot::Bot, letter};
    let (fake, url) = Fake::start().await;
    let bot = Arc::new(Bot::new(&url, "TOKEN", None).unwrap());
    let app = router(AppState {
        db: db.clone(),
        webhook_secret: "sir".into(),
        behind_proxy: true,
        bot: Some(bot.clone()),
        site_key: None,
    });
    let mut ali = Browser::new(&app, "10.0.0.7");
    assert_eq!(ali.login("910000000", PASSWORD).await, OK);
    let oila = s.id_of(owner, "Oila").await;
    let form = |scope: &str, ids: Value, side: &str| json!({"scope": scope, "ids": ids, "side": side, "text": "{ism} <ertaga> kelsin"});
    let (uri, reach) = ("/api/letters", "/api/letters/reach");

    // Dars ko'chsa, qaytsa yoki jadval o'zgarsa, guruh va o'qituvchisi biladi. Tekshirib ko'rish xabar yubormaydi.
    let clear = "DELETE FROM letter_to; DELETE FROM letter";
    db.execute_unprepared(clear).await.unwrap();
    let news = async || {
        letter::tick(db, &bot, chrono::Utc::now()).await.unwrap();
        fake.take("sendMessage")
    };
    let day = |n| crm::timetable::today() + Days::new(n);
    let moves = format!("/api/groups/{oila}/moves");
    let to = || slot(day(8), "21:30", "22:30", &s.rooms[0]);
    assert_eq!(
        owner
            .send("POST", &moves, moving(day(8), to(), true))
            .await
            .0,
        OK
    );
    assert!(news().await.is_empty());
    let (status, got) = owner
        .send("POST", &moves, moving(day(8), to(), false))
        .await;
    assert_eq!(status, OK, "{got}");
    let got = news().await;
    for chat in [501, 502, 503, 506] {
        let chat = format!("\r\n\r\n{chat}\r\n");
        assert_eq!(
            got.iter().filter(|m| m.contains(&chat)).count(),
            1,
            "{chat}: {got:?}"
        );
    }
    assert!(
        got.iter().all(|m| m.contains("Dars ko'chirildi</b>")
            && m.contains("Oila")
            && m.contains("21:30")
            && m.contains("O'qituvchi: ")),
        "{got:?}"
    );
    let kid = |chat: i64| {
        let own = got
            .iter()
            .find(|m| m.contains(&format!("\r\n\r\n{chat}\r\n")));
        own.unwrap().contains("Farzandingiz: ")
    };
    assert_eq!([501, 502, 503].map(kid), [true, true, false], "{got:?}");
    let sql = "SELECT id FROM lesson_move WHERE cancelled_at IS NULL ORDER BY id DESC LIMIT 1";
    let row = db
        .query_one_raw(Statement::from_string(db.get_database_backend(), sql))
        .await;
    let id: i64 = row.unwrap().unwrap().try_get("", "id").unwrap();
    let (status, got) = owner
        .send("POST", &format!("/api/moves/{id}/undo"), json!({}))
        .await;
    assert_eq!(status, OK, "{got}");
    let got = news().await;
    assert!(
        got.len() == 4 && got[0].contains("o'z vaqtiga qaytdi"),
        "{got:?}"
    );
    // Xato ko'chirish hech narsa yubormaydi.
    let bad = moving(day(8), slot(day(8), "22:30", "21:30", &s.rooms[0]), false);
    assert_ne!(owner.send("POST", &moves, bad).await.0, OK);
    assert!(news().await.is_empty());
    db.execute_unprepared(clear).await.unwrap();

    // O'qituvchi va vaqt birga almashsa, eskisining bandligi xalaqit bermaydi.
    let busy = s.group("Band", &s.ali, "05:00", "06:00", &s.rooms[0]);
    let free = s.group("Almashgan", &s.ali, "06:00", "07:00", &s.rooms[1]);
    let (status, busy) = owner.send("POST", "/api/groups", busy).await;
    assert_eq!(status, OK, "{busy}");
    let (status, id) = owner.send("POST", "/api/groups", free).await;
    assert_eq!(status, OK, "{id}");
    let both = s.group("Almashgan", &s.vali, "05:00", "06:00", &s.rooms[1]);
    let (status, got) = owner.send("PUT", &format!("/api/groups/{id}"), both).await;
    assert_eq!(status, OK, "{got}");
    for id in [busy, id] {
        let uri = format!("/api/groups/{id}/archive");
        assert_eq!(
            owner.send("POST", &uri, json!({"archived": true})).await.0,
            OK
        );
    }

    // Oldindan: kimga boradi va kimga yetmaydi. Ota-ona ikkita Telegram'da.
    let (status, got) = ali
        .send("POST", reach, form("guruhlar", json!([oila]), "ota"))
        .await;
    assert_eq!((status, &got["people"]), (OK, &json!(2)), "{got}");
    assert!(got["missed"].to_string().contains("Begona"), "{got}");
    let (_, got) = ali
        .send("POST", reach, form("guruhlar", json!([oila]), "ikkalasi"))
        .await;
    assert_eq!(got["people"], 3, "{got}");

    // O'qituvchi begona guruhga yozolmaydi, ulanmagan odamga va bo'sh xabar ham ketmaydi.
    let (_, all) = owner.get("/api/groups").await;
    let other = all
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["teacher"] != "Ali");
    let other = json!([other.unwrap()["id"]]);
    assert_eq!(
        ali.send("POST", uri, form("guruhlar", other, "ota"))
            .await
            .0,
        MISSING
    );
    assert_eq!(
        ali.send("POST", uri, form("guruhlar", json!([]), "ota"))
            .await
            .0,
        BAD
    );
    let (_, page) = owner.get("/api/students?q=Begona").await;
    let begona = json!([page["rows"][0]["id"]]);
    assert_eq!(
        ali.send("POST", uri, form("oquvchilar", begona, "ota"))
            .await
            .0,
        CONFLICT
    );
    let mut empty = form("guruhlar", json!([oila]), "ota");
    empty["text"] = json!(" \u{1} ");
    assert_eq!(ali.send("POST", uri, empty).await.0, BAD);

    // Ikki marta bosilsa ham bir marta boradi.
    let one = || form("guruhlar", json!([oila]), "ota");
    let (status, got) = ali.send("POST", uri, one()).await;
    assert_eq!(status, OK, "{got}");
    assert_eq!(ali.send("POST", uri, one()).await.0, CONFLICT);
    let gone = json!({"ok": false, "description": "Forbidden: bot was blocked by the user"});
    *fake.next.lock().unwrap() = Some(gone);
    let tick = || letter::tick(db, &bot, chrono::Utc::now());
    tick().await.unwrap();
    let got = fake.take("sendMessage");
    assert!(got.len() == 2 && got[1].contains("Nodira"), "{got:?}");
    assert!(
        got[1].contains("&lt;ertaga&gt; kelsin") && got[1].contains("Ali"),
        "{got:?}"
    );
    tick().await.unwrap();
    assert!(fake.take("sendMessage").is_empty());
    let (_, page) = ali.get(uri).await;
    let row = &page["rows"][0];
    assert_eq!(
        (&row["total"], &row["sent"], &row["failed"]),
        (&json!(2), &json!(1), &json!(1)),
        "{row}"
    );

    // Javob saytda ko'rinadi va yozgan xodimning o'ziga boradi. Tugmalar javob emas, begona odam ham.
    let write = async |n: i64, chat: i64, text: &str| {
        let m =
            json!({"chat": {"id": chat, "type": "private"}, "from": {"id": chat}, "text": text});
        let (status, got) = Browser::new(&app, "10.0.0.9")
            .send_from(
                "sir",
                "POST",
                "/api/telegram/webhook",
                json!({"update_id": 6500 + n, "message": m}),
            )
            .await;
        assert_eq!(status, OK);
        got["text"].to_string()
    };
    assert!(!write(1, 502, "Dars jadvali").await.contains("yetkazildi"));
    assert!(!write(2, 503, "Salom").await.contains("yetkazildi"));
    assert!(write(3, 502, "Kasal <edi>").await.contains("yetkazildi"));
    let mut got = vec![];
    for _ in 0..100 {
        got = fake.take("sendMessage");
        if !got.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(
        got.len() == 1 && got[0].contains("506") && got[0].contains("Kasal &lt;edi&gt;"),
        "{got:?}"
    );
    write(4, 502, "Ertaga boradi").await;
    let (_, page) = ali.get(uri).await;
    let answer = &page["rows"][0]["replies"][0];
    assert_eq!(answer["text"], "Kasal <edi>\nErtaga boradi", "{page}");

    // Rahbar hammanikini ko'radi, o'qituvchi faqat o'zinikini.
    let (status, got) = owner
        .send("POST", uri, form("hamma", json!([]), "ikkalasi"))
        .await;
    assert_eq!(status, OK, "{got}");
    let count = async |b: &mut Browser| b.get(uri).await.1["rows"].as_array().unwrap().len();
    assert_eq!((count(owner).await, count(&mut ali).await), (2, 1));
    // Bloklagan ota-ona keyingi tekshiruvlar uchun qaytadi.
    let sql = "UPDATE chat SET off_at = NULL";
    db.execute_unprepared(sql).await.unwrap();
}

/// Lavhalar: bo'laklab yuklanadi, tasdiqlangandagina ota-onalarga bitta albom bo'lib, bir marta boradi.
async fn shots(db: &DatabaseConnection, owner: &mut Browser, s: &Study) {
    use crm::{bot::Bot, letter};
    let (fake, url) = Fake::start().await;
    let mut bot = Bot::new(&url, "TOKEN", Some(-100)).unwrap();
    bot.site = Some("https://sinov.example".into());
    let bot = Arc::new(bot);
    let app = router(AppState {
        db: db.clone(),
        webhook_secret: "sir".into(),
        behind_proxy: true,
        bot: Some(bot.clone()),
        site_key: None,
    });
    let mut ali = Browser::new(&app, "10.0.0.7");
    assert_eq!(ali.login("910000000", PASSWORD).await, OK);
    let mut vali = Browser::new(&app, "10.0.0.8");
    let oila = s.id_of(owner, "Oila").await;
    let day = crm::timetable::today();
    let uri = format!("/api/groups/{oila}/shots?day={day}");
    let form = |video: bool, size: usize| json!({"video": video, "size": size, "width": 640, "height": 360, "secs": 7});
    let group = || async { bot.tick(db, chrono::TimeDelta::zero()).await.unwrap() };
    let people = || async { letter::tick(db, &bot, chrono::Utc::now()).await.unwrap() };
    db.execute_unprepared("DELETE FROM letter_to; DELETE FROM letter")
        .await
        .unwrap();

    // Chegaralar: 50 MB dan katta, kelajakdagi kun, begona o'qituvchi, kirmagan odam.
    assert_eq!(ali.send("POST", &uri, form(true, 50_000_001)).await.0, BAD);
    let late = format!("/api/groups/{oila}/shots?day={}", day + Days::new(1));
    assert_eq!(ali.send("POST", &late, form(true, 9)).await.0, BAD);
    assert_eq!(vali.get(&uri).await.0, StatusCode::UNAUTHORIZED);
    let (_, all) = owner.get("/api/groups").await;
    let all = all.as_array().unwrap();
    let other = &all.iter().find(|g| g["teacher"] != "Ali").unwrap()["id"];
    let other = format!("/api/groups/{other}/shots?day={day}");
    assert_eq!(ali.send("POST", &other, form(true, 9)).await.0, MISSING);

    // Video ikki bo'lakda, ikkinchisi oldin kelsa ham.
    let mut film = b"\0\0\0\x18ftypmp42".to_vec();
    film.resize(900_005, 7);
    film.extend(b"OXIRI");
    let (status, video) = ali.send("POST", &uri, form(true, film.len())).await;
    assert_eq!(status, OK, "{video}");
    let part = |id: &Value, n: i32| format!("/api/shots/{id}/parts/{n}");
    let put =
        async |b: &Browser, uri: String, bytes: &[u8]| b.raw("PUT", &uri, bytes.to_vec()).await.0;
    assert_eq!(put(&ali, part(&video, 1), &film[..10]).await, BAD);
    assert_eq!(put(&ali, part(&video, 3), b"x").await, BAD);
    assert_eq!(put(&ali, part(&video, 1), &vec![7; 900_000]).await, BAD);
    assert_eq!(put(&ali, part(&video, 2), &film[900_000..]).await, OK);
    group().await;
    assert!(fake.take("sendVideo").is_empty(), "to'liq kelmagan");
    assert_eq!(ali.get(&uri).await.1[0]["shots"][0]["thumb"], false);
    assert_eq!(put(&ali, part(&video, 0), &picture(9, 9)).await, OK);
    assert_eq!(ali.get(&uri).await.1[0]["shots"][0]["thumb"], true);
    for _ in 0..2 {
        assert_eq!(put(&ali, part(&video, 1), &film[..900_000]).await, OK);
    }
    let (_, list) = ali.get(&uri).await;
    let album = list[0]["id"].clone();
    let send = format!("/api/albums/{album}/send");
    let note = format!("/api/albums/{album}");
    let now = async |b: &mut Browser, note: &str| {
        let (_, list) = b.get(&uri).await;
        let ids = list[0]["shots"].as_array().unwrap().iter();
        json!({"note": note, "shots": ids.map(|x| x["id"].clone()).collect::<Vec<_>>()})
    };

    // O'qituvchi yuborolmaydi, rahbar shu odamning o'ziga ruxsat bersa yuboradi.
    let body = now(&mut ali, "").await;
    let got = ali.send("POST", &send, body.clone()).await.0;
    assert_eq!(got, StatusCode::FORBIDDEN);
    assert_eq!(ali.get("/api/shots").await.0, StatusCode::FORBIDDEN);
    let (_, people_list) = owner.get("/api/staff").await;
    let me = people_list.as_array().unwrap().iter();
    let me = me.clone().find(|p| p["name"] == "Ali").unwrap().clone();
    let trust = async |owner: &mut Browser, on: bool| {
        let mut f = me.clone();
        f["shares"] = json!(on);
        let uri = format!("/api/staff/{}", me["id"]);
        let (status, got) = owner.send("PUT", &uri, f).await;
        assert_eq!(status, OK, "{got}");
    };
    trust(owner, true).await;
    assert_eq!(ali.get("/api/me").await.1["shares"], true);
    assert_eq!(ali.send("POST", &send, body).await.0, CONFLICT); // hali yuklanyapti

    // Guruhga yuklanadi, bazada faqat file_id qoladi.
    group().await;
    let sent = fake.take("sendVideo");
    assert_eq!(sent.len(), 1);
    assert!(
        sent[0].contains("Oila") && sent[0].contains("OXIRI") && sent[0].contains("muqova.jpg")
    );
    let left = crm::entity::shot_part::Entity::find().count(db).await;
    assert_eq!(left.unwrap(), 0);
    let one = format!("/api/shots/{video}");
    assert_eq!(ali.raw("GET", &one, vec![]).await.1, b"telegramdagi rasm");
    assert_eq!(put(&ali, part(&video, 1), &film[..900_000]).await, CONFLICT);

    // Ovozsiz video GIF bo'lib qoladi: albomga kirmaydi, sababi aytiladi.
    let (_, mute) = ali.send("POST", &uri, form(true, 20)).await;
    assert_eq!(put(&ali, part(&mute, 1), &film[..20]).await, OK);
    let gif = json!({"ok": true, "result": {"animation": {"file_id": "gif"}, "document": {}}});
    *fake.next.lock().unwrap() = Some(gif);
    group().await;
    let (_, list) = ali.get(&uri).await;
    let why = list[0]["shots"][1]["error"].to_string();
    assert!(why.contains("GIF"), "{list}");
    let gone = format!("/api/shots/{mute}");
    assert_eq!(ali.send("DELETE", &gone, json!({})).await.0, OK);

    // Rasm va Telegram olmagan fayl. Olinmagani turganda yuborilmaydi.
    let mut add = async || {
        let (status, id) = ali.send("POST", &uri, form(false, 500)).await;
        assert_eq!(status, OK, "{id}");
        id
    };
    let (photo, broken) = (add().await, add().await);
    let shot = picture(9, 9);
    // Rasm hajmi e'lon qilinganidek bo'lishi shart.
    assert_eq!(put(&ali, part(&photo, 1), &shot).await, BAD);
    let sql = format!("UPDATE shot SET size = {} WHERE video = FALSE", shot.len());
    db.execute_unprepared(&sql).await.unwrap();
    assert_eq!(put(&ali, part(&photo, 1), &shot).await, OK);
    group().await;
    assert_eq!(put(&ali, part(&broken, 1), &shot).await, OK);
    let no = json!({"ok": false, "description": "Bad Request: PHOTO_INVALID_DIMENSIONS"});
    *fake.next.lock().unwrap() = Some(no);
    group().await;
    let (_, list) = ali.get(&uri).await;
    assert_eq!(list[0]["shots"].as_array().unwrap().len(), 3, "{list}");
    assert!(
        list[0]["shots"][2]["error"]
            .to_string()
            .contains("qabul qilmadi"),
        "{list}"
    );
    let body = now(&mut ali, "").await;
    assert_eq!(ali.send("POST", &send, body).await.0, CONFLICT);
    let gone = format!("/api/shots/{broken}");
    assert_eq!(ali.send("DELETE", &gone, json!({})).await.0, OK);

    // Izoh yoziladi, lekin tasdiqlanmaguncha hech kimga bormaydi.
    let body = now(&mut ali, " Bugun <o'yin> \u{1}bo'ldi ").await;
    // Ekranda ko'rinmagan lavha qo'shilib qolgan bo'lsa, saqlanmaydi ham, yuborilmaydi ham.
    let stale = json!({"note": "", "shots": [body["shots"][0]]});
    assert_eq!(ali.send("PUT", &note, stale.clone()).await.0, CONFLICT);
    assert_eq!(ali.send("POST", &send, stale).await.0, CONFLICT);
    assert_eq!(ali.send("PUT", &note, body.clone()).await.0, OK);
    people().await;
    fake.take("sendVideo");
    let (a, b) = {
        let mut twin = Browser::new(&app, "10.0.0.7");
        twin.cookie.clone_from(&ali.cookie);
        tokio::join!(
            ali.send("POST", &send, body.clone()),
            twin.send("POST", &send, body.clone())
        )
    };
    let mut both = [a.0, b.0];
    both.sort();
    assert_eq!(both, [OK, CONFLICT], "{a:?} {b:?}");
    people().await;
    people().await;
    let got = fake.take("sendMediaGroup");
    assert_eq!(got.len(), 2, "{got:?}"); // ota-ona ikkita Telegram'da
    for m in &got {
        assert_eq!(m.matches("Bugun &lt;o'yin&gt; bo'ldi").count(), 1, "{m}");
        assert!(
            m.contains("video-") && m.contains("rasm-") && m.contains("Oila"),
            "{m}"
        );
    }
    // Yuborilgani o'zgarmaydi, keyingisi yangi albom. Bittasi o'zi boradi, albom emas.
    assert_eq!(ali.send("PUT", &note, body).await.0, CONFLICT);
    assert_eq!(ali.send("DELETE", &one, json!({})).await.0, CONFLICT);
    let small = &film[..20];
    let (_, next) = ali.send("POST", &uri, form(true, 20)).await;
    assert_eq!(put(&ali, part(&next, 1), small).await, OK);
    group().await;
    fake.take("");
    let (_, list) = ali.get(&uri).await;
    assert_eq!(list.as_array().unwrap().len(), 2, "{list}");
    let send = format!("/api/albums/{}/send", list[0]["id"]);
    let body = now(&mut ali, "").await;
    assert_eq!(ali.send("POST", &send, body).await.0, OK);
    people().await;
    let got = fake.take("sendVideo");
    assert!(got.len() == 2 && got[0].contains("video-"), "{got:?}");
    let (_, page) = ali.get("/api/letters").await;
    assert_eq!(
        (&page["rows"][0]["sent"], &page["rows"][1]["sent"]),
        (&json!(2), &json!(2)),
        "{page}"
    );

    // Qabul xodimi (jurnalni faqat ko'radi) ham qo'sha oladi, o'qituvchi ham, xabar yuboruvchi ham bo'lmagan odam qo'sha olmaydi.
    let mut role = async |can: Value| {
        let body =
            json!({"name": format!("Lavhachi {can}").replace('"', ""), "note": "", "can": can});
        let (status, id) = owner.send("POST", "/api/roles", body).await;
        assert_eq!(status, OK, "{id}");
        id
    };
    let desk = role(json!({"davomat": 1, "xabarlar": 2})).await;
    let mute = role(json!({"davomat": 2})).await;
    for (phone, role, want) in [
        ("966660011", &desk, OK),
        ("966660012", &mute, StatusCode::FORBIDDEN),
    ] {
        let body = json!({"name": "Lavhachi", "phone": phone, "role_id": role, "branch_id": null, "password": "vaqtincha-1"});
        let (status, got) = owner.send("POST", "/api/staff", body).await;
        assert_eq!(status, OK, "{got}");
        assert_eq!(vali.login(phone, "vaqtincha-1").await, OK);
        let body = json!({"old": "vaqtincha-1", "new": PASSWORD});
        let (status, got) = vali.send("POST", "/api/me/password", body).await;
        assert_eq!(status, OK, "{got}");
        assert_eq!(vali.send("POST", &uri, form(true, 20)).await.0, want);
    }

    // Ruxsatsiz o'qituvchi saqlaydi: yubora oladigan xodimga albom va tugma boradi, ota-onaga hech narsa.
    db.execute_unprepared("DELETE FROM shot; DELETE FROM album")
        .await
        .unwrap();
    trust(owner, false).await;
    let link = json!({"update_id": 9_000_001, "message": {"chat": {"id": 611, "type": "private"}, "from": {"id": 611},
        "contact": {"phone_number": "998966660011", "user_id": 611}}});
    let hook = "/api/telegram/webhook";
    assert_eq!(vali.send_from("sir", "POST", hook, link).await.0, OK);
    let (_, film_id) = ali.send("POST", &uri, form(true, 20)).await;
    assert_eq!(put(&ali, part(&film_id, 1), &film[..20]).await, OK);
    let (_, list) = ali.get(&uri).await;
    let one = format!("/api/albums/{}", list[0]["id"]);
    let tell = async || crm::shot::tell(db, &bot, chrono::Utc::now()).await;
    let body = now(&mut ali, "Mashq qildik").await;
    fake.take("");
    assert_eq!(ali.send("PUT", &one, body.clone()).await.0, OK);
    tell().await.unwrap();
    assert!(fake.take("sendVideo").is_empty(), "hali Telegram'da emas");
    group().await;
    fake.take("");
    // Telegram kutishni so'rasa, xabar yo'qolmaydi.
    let slow = json!({"ok": false, "error_code": 429, "description": "Too Many Requests", "parameters": {"retry_after": 1}});
    *fake.next.lock().unwrap() = Some(slow);
    assert!(tell().await.is_err());
    fake.take("");
    tell().await.unwrap();
    let calls = fake.calls.lock().unwrap().clone();
    let to = |m: &str| {
        let own = calls.iter().filter(|c| c.0 == m && c.1.contains("611"));
        own.map(|c| c.1.clone()).collect::<Vec<_>>()
    };
    let (films, asks) = (to("sendVideo"), to("sendMessage"));
    assert!(
        films.len() == 1 && films[0].contains("Mashq qildik"),
        "{calls:?}"
    );
    let path = format!("/davomat?guruh={oila}&qism=lavha&kun={day}");
    assert!(asks.len() == 1 && asks[0].contains(&path), "{calls:?}");
    people().await;
    fake.take("");
    tell().await.unwrap();
    people().await;
    assert!(fake.calls.lock().unwrap().is_empty(), "bir marta aytiladi");

    // Yuboradiganlar ro'yxatida turadi. O'qituvchi o'zgartirsa, qayta saqlaguncha chiqib turadi.
    assert_eq!(vali.login("966660011", PASSWORD).await, OK);
    let (_, wait) = vali.get("/api/shots").await;
    assert!(
        wait.to_string().contains(&format!("\"group_id\":{oila}")),
        "{wait}"
    );
    let (_, extra) = ali.send("POST", &uri, form(true, 20)).await;
    assert_eq!(vali.get("/api/shots").await.1, json!([]));
    let gone = format!("/api/shots/{extra}");
    assert_eq!(ali.send("DELETE", &gone, json!({})).await.0, OK);
    assert_eq!(ali.send("PUT", &one, body.clone()).await.0, OK);
    assert_eq!(vali.get("/api/shots").await.1[0]["count"], 1);

    // Administrator izohni o'zgartirib yuboradi: ota-onaga faqat sarlavha, dars va izoh boradi.
    let mut body = body;
    body["note"] = json!("Tuzatilgan izoh");
    let send = format!("{one}/send");
    assert_eq!(vali.send("POST", &send, body).await.0, OK);
    assert_eq!(vali.get("/api/shots").await.1, json!([]));
    fake.take("");
    people().await;
    people().await;
    let got = fake.take("sendVideo");
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(got[0].contains("Tuzatilgan izoh") && got[0].contains("O'qituvchi: Ali"));
    assert!(got.iter().all(|m| m.contains("Farzand")), "{got:?}");
}

/// Eslatma: faqat egasi va bergan odam ko'radi, vaqti kelganda bir marta boradi, takrorlanadigani davom etadi.
async fn todos(db: &DatabaseConnection, owner: &mut Browser) {
    use crm::{bot::Bot, todo};
    let (fake, url) = Fake::start().await;
    let bot = Arc::new(Bot::new(&url, "TOKEN", None).unwrap());
    let app = router(AppState {
        db: db.clone(),
        webhook_secret: "sir".into(),
        behind_proxy: true,
        bot: Some(bot.clone()),
        site_key: None,
    });
    let mut ali = Browser::new(&app, "10.0.0.7");
    assert_eq!(ali.login("910000000", PASSWORD).await, OK);
    let uri = "/api/todos";
    let day = crm::timetable::today() + Days::new(1);
    let form = |text: &str, repeat: &str, to: Value| json!({"text": text, "day": day, "time": "09:00", "repeat": repeat, "staff_id": to});
    let (_, got) = owner.get(uri).await;
    let people = got["people"].as_array().unwrap();
    let ali_id = people.iter().find(|p| p["name"] == "Ali").unwrap()["id"].clone();
    // O'qituvchi o'ziga qo'yadi, boshqaga topshirolmaydi.
    let (_, got) = ali.get(uri).await;
    assert_eq!(got["people"], json!([]));
    let boss = form("Salom", "bir", json!(1));
    assert_eq!(ali.send("POST", uri, boss).await.0, StatusCode::FORBIDDEN);
    assert_eq!(
        ali.send("POST", uri, form(" \u{1} ", "bir", Value::Null))
            .await
            .0,
        BAD
    );
    let mut past = form("Kecha", "bir", Value::Null);
    past["day"] = json!(day - Days::new(2));
    assert_eq!(ali.send("POST", uri, past).await.0, BAD);
    assert_eq!(
        ali.send("POST", uri, form("O'zimga", "kun", Value::Null))
            .await
            .0,
        OK
    );
    let plain = std::mem::replace(&mut owner.app, app.clone());
    let (status, got) = owner
        .send("POST", uri, form("Daftar <olish>", "bir", ali_id))
        .await;
    owner.app = plain;
    assert_eq!(status, OK, "{got}");

    // Topshiriq darrov aytiladi, vaqti kelganda yana eslatiladi.
    let mut now = vec![];
    for _ in 0..100 {
        now = fake.take("sendMessage");
        if !now.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(
        now.len() == 1 && now[0].contains("Yangi topshiriq") && now[0].contains("Daftar"),
        "{now:?}"
    );

    let at = |n: u64, time: &str| {
        let time = chrono::NaiveTime::parse_from_str(time, "%H:%M").unwrap();
        ((day + Days::new(n)).and_time(time) - chrono::Duration::hours(5)).and_utc()
    };
    let tick = async |now| {
        todo::tick(db, &bot, now).await.unwrap();
        fake.take("sendMessage")
    };
    assert!(tick(at(0, "08:59")).await.is_empty());
    let got = tick(at(0, "09:00")).await;
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(
        got[1].contains("Daftar &lt;olish&gt;") && got[1].contains("topshirgan"),
        "{got:?}"
    );
    assert!(tick(at(0, "09:01")).await.is_empty());
    let (_, got) = ali.get(uri).await;
    let mine = got["mine"].as_array().unwrap();
    assert!(
        mine.len() == 2 && mine.iter().all(|t| t["due"] == true),
        "{got}"
    );
    let id = |text: &str| mine.iter().find(|t| t["text"] == text).unwrap()["id"].clone();
    let (own, task) = (id("O'zimga"), id("Daftar <olish>"));

    // Bergan odam bajardi deya olmaydi, olgan odam o'chira olmaydi. Begonaniki topilmaydi.
    let act = |id: &Value, what: &str| format!("{uri}/{id}/{what}");
    assert_eq!(
        owner.send("POST", &act(&task, "done"), json!({})).await.0,
        MISSING
    );
    assert_eq!(
        ali.send("POST", &act(&task, "remove"), json!({})).await.0,
        MISSING
    );
    assert_eq!(
        owner.send("POST", &act(&own, "remove"), json!({})).await.0,
        MISSING
    );
    for id in [&task, &own] {
        assert_eq!(ali.send("POST", &act(id, "done"), json!({})).await.0, OK);
    }
    let (_, got) = owner.get(uri).await;
    assert_eq!(
        (
            &got["given"][0]["done"],
            got["given"].as_array().unwrap().len()
        ),
        (&json!(true), 1),
        "{got}"
    );
    // Har kungisi yana keladi, bir martaligi kelmaydi. O'chirilgani jim.
    assert_eq!(tick(at(1, "09:00")).await.len(), 1);
    let uri_own = format!("{uri}/{own}");
    let (status, got) = ali
        .send("PUT", &uri_own, form("Yangi matn", "oy", Value::Null))
        .await;
    assert_eq!(status, OK, "{got}");
    let got = tick(at(0, "09:00")).await;
    assert!(got.len() == 1 && got[0].contains("Yangi matn"), "{got:?}");
    assert_eq!(
        ali.send("POST", &act(&own, "remove"), json!({})).await.0,
        OK
    );
    assert!(tick(at(60, "09:00")).await.is_empty());
    assert_eq!(ali.get(uri).await.1["mine"].as_array().unwrap().len(), 1);
}

async fn telegram_cabinet(db: &DatabaseConnection, owner: &mut Browser) {
    use crm::{bot::Bot, entity::login};
    use hmac::{Hmac, KeyInit, Mac};
    type Sign = Hmac<sha2::Sha256>;
    let (fake, url) = Fake::start().await;
    let mut bot = Bot::new(&url, "TOKEN", None).unwrap();
    bot.site = Some("https://sinov.example".into());
    let app = router(AppState {
        db: db.clone(),
        webhook_secret: "sir".into(),
        behind_proxy: true,
        bot: Some(Arc::new(bot)),
        site_key: None,
    });
    let data = |id: i64, age: i64| {
        let at = chrono::Utc::now().timestamp() - age;
        let user = format!("{{\"id\":{id}}}");
        let text = format!("auth_date={at}\nsignature=x\nuser={user}");
        let key = Sign::new_from_slice(b"WebAppData").unwrap();
        let key = key.chain_update("TOKEN").finalize().into_bytes();
        let sign = Sign::new_from_slice(&key).unwrap().chain_update(text);
        let bytes = sign.finalize().into_bytes();
        let hash: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        json!({"data": format!("user=%7B%22id%22%3A{id}%7D&auth_date={at}&signature=x&hash={hash}")})
    };
    let guest = || Browser::new(&app, "10.0.0.8");
    let uri = "/api/login/telegram";
    let sql = "UPDATE student SET phone = NULL WHERE name = 'Nodira'";
    db.execute_unprepared(sql).await.unwrap();

    // Eskirgan, soxta, ulanmagan va ro'yxatda yo'q odam kira olmaydi. Boshqa saytdan ham bo'lmaydi.
    let mut forged = data(502, 0);
    forged["data"] = json!(forged["data"].as_str().unwrap().replace("502", "506"));
    for body in [data(502, 3700), forged, data(599, 0), data(505, 0)] {
        let mut b = guest();
        assert_eq!(b.send("POST", uri, body).await.0, CONFLICT);
        assert_eq!(b.get("/api/me").await.0, StatusCode::UNAUTHORIZED);
    }
    let mut b = guest();
    let got = b.send_from("cross-site", "POST", uri, data(502, 0)).await;
    assert_eq!(got.0, StatusCode::FORBIDDEN);

    // Qayta ochganda yangi kirish yozilmaydi.
    let count = || login::Entity::find().filter(login::Column::How.eq("telegram"));
    let mut parent = guest();
    for _ in 0..2 {
        let (status, me) = parent.send("POST", uri, data(502, 0)).await;
        assert_eq!(status, OK, "{me}");
        assert_eq!(me["kids"].as_array().unwrap().len(), 2, "{me}");
    }
    assert_eq!(count().count(db).await.unwrap(), 1);
    let (_, page) = owner.get("/api/logins").await;
    assert_eq!(page["rows"][0]["telegram"], true, "{page}");
    // Raqam boshqa Telegram'ga o'tgan: eskisi endi kira olmaydi.
    assert_eq!(guest().send("POST", uri, data(501, 0)).await.0, CONFLICT);

    // Shu telefonda boshqa akkaunt ochilsa, oldingisi yopiladi. Bu ota-onaga parol hech qachon berilmagan.
    let before = parent.clone();
    // Raqami CRM'da almashtirilgan bo'lsa, avval yangisini botga yuboradi.
    assert_eq!(guest().send("POST", uri, data(504, 0)).await.0, CONFLICT);
    for sql in [
        "UPDATE student SET parent_phone = '955550066' WHERE name = 'Begona'",
        "UPDATE chat SET phone = '955550066' WHERE telegram_id = 504",
    ] {
        db.execute_unprepared(sql).await.unwrap();
    }
    let (status, me) = parent.send("POST", uri, data(504, 0)).await;
    assert_eq!(
        (status, &me["kids"][0]["name"]),
        (OK, &json!("Begona")),
        "{me}"
    );
    assert_eq!(me["password"], false, "{me}");
    assert_eq!(parent.get("/api/students").await.0, StatusCode::FORBIDDEN);
    let mut before = before;
    assert_eq!(before.get("/api/me").await.0, StatusCode::UNAUTHORIZED);

    // Xodim ham parolsiz. Vaqtinchalik parol bilan kirgan odam esa baribir uni almashtiradi.
    let sql = "UPDATE account SET must_change = TRUE WHERE phone = '910000000'";
    db.execute_unprepared(sql).await.unwrap();
    let mut ali = guest();
    let (status, me) = ali.send("POST", uri, data(506, 0)).await;
    assert_eq!((status, &me["must_change"]), (OK, &json!(false)), "{me}");
    assert_eq!(ali.get("/api/groups").await.0, OK);
    let row = crm::entity::account::Entity::find()
        .filter(crm::entity::account::Column::Phone.eq("910000000"));
    assert!(row.one(db).await.unwrap().unwrap().must_change);
    // Ishdan ketgan xodimning ochiq kirishi ham, yangisi ham yopiq.
    let sql = "UPDATE staff SET archived_at = CURRENT_TIMESTAMP WHERE name = 'Ali'";
    db.execute_unprepared(sql).await.unwrap();
    assert_ne!(ali.get("/api/groups").await.0, OK);
    assert_eq!(guest().send("POST", uri, data(506, 0)).await.0, CONFLICT);

    // Bolaning raqami deb onasiniki yozilgan: bot kimligini so'raydi.
    let sql = "UPDATE student SET phone = '955550077', parent_phone = NULL WHERE name = 'Nodira'";
    db.execute_unprepared(sql).await.unwrap();
    let update = std::cell::Cell::new(7000);
    let write = async |more: Value| {
        update.set(update.get() + 1);
        let mut m = json!({"chat": {"id": 507, "type": "private"}, "from": {"id": 507}});
        m.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        let body = json!({"update_id": update.get(), "message": m});
        let hook = "/api/telegram/webhook";
        guest().send_from("sir", "POST", hook, body).await.1
    };
    let got = write(json!({"contact": {"phone_number": "998955550077", "user_id": 507}})).await;
    assert!(
        got["text"].as_str().unwrap().contains("Siz ota-onamisiz"),
        "{got}"
    );
    let got = write(json!({"text": "👪 Ota-onasiman"})).await;
    assert!(
        got["text"]
            .as_str()
            .unwrap()
            .contains("Farzandingiz: Nodira"),
        "{got}"
    );
    let (_, page) = owner.get("/api/students?q=Nodira").await;
    assert_eq!(page["rows"][0]["parent_phone"], "955550077", "{page}");
    // Davomat va baho chizma bo'lib boradi. Telegram uni olmasa, oddiy xabar boradi.
    let sent = async |method: &str| {
        for _ in 0..100 {
            let got = fake.take(method);
            if !got.is_empty() {
                return got;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        panic!("{method} ketmadi");
    };
    for button in ["Davomat", "Baholar"] {
        assert_eq!(write(json!({"text": button})).await, Value::Null);
        let got = sent("sendWidget").await;
        assert!(
            got.len() == 1 && got[0].contains("<h3>Nodira</h3>"),
            "{got:?}"
        );
        assert!(got[0].contains("https://sinov.example/"), "{got:?}");
    }
    *fake.next.lock().unwrap() = Some(json!({"ok": false, "description": "Bad Request"}));
    write(json!({"text": "Baholar"})).await;
    let got = sent("sendMessage").await;
    assert!(
        got[0].contains("Nodira</b>") && got[0].contains("Oila"),
        "{got:?}"
    );
    // Ota-ona raqami bor bo'lsa, so'ramaydi ham, o'zgartirmaydi ham.
    let sql = "UPDATE student SET parent_phone = '955550009' WHERE name = 'Nodira'";
    db.execute_unprepared(sql).await.unwrap();
    for text in ["/start", "👪 Ota-onasiman"] {
        let got = write(json!({"text": text})).await;
        assert!(
            !got["text"].as_str().unwrap().contains("Farzandingiz"),
            "{got}"
        );
    }
    let (_, page) = owner.get("/api/students?q=Nodira").await;
    assert_eq!(page["rows"][0]["parent_phone"], "955550009", "{page}");
    // Kabinet tugmasi: matn yonida Telegram ichida ochiladigan havola.
    let got = write(json!({"text": "🔐 Kabinet"})).await;
    let url = &got["reply_markup"]["inline_keyboard"][0][0]["web_app"]["url"];
    assert_eq!(url, "https://sinov.example/", "{got}");

    // Buvisi: ota-ona bilan bir xil xabar oladi va kabinetga kiradi, olib tashlansa shu zahoti yo'q.
    let id = &page["rows"][0]["id"];
    let uri = format!("/api/students/{id}/relatives");
    let kin = |name: &str, phone: &str| json!({"name": name, "phone": phone});
    for (want, body) in [
        (BAD, kin("", "955550088")),
        (BAD, kin("Buvisi", "12")),
        (CONFLICT, kin("Onasi", "955550009")),
        (OK, kin("Buvisi", "955550088")),
        (CONFLICT, kin("Bobosi", "955550088")),
    ] {
        let got = owner.send("POST", &uri, body).await;
        assert_eq!(got.0, want, "{}", got.1);
    }
    let got = write(json!({"contact": {"phone_number": "998955550088", "user_id": 507}})).await;
    let text = got["text"].as_str().unwrap();
    assert!(text.contains("Farzandingiz: Nodira"), "{got}");
    let (_, full) = owner.get(&format!("/api/students/{id}")).await;
    let row = &full["relatives"][0];
    assert_eq!(
        (&row["name"], &row["bot"]),
        (&json!("Buvisi"), &json!(true))
    );
    let (_, found) = owner.get("/api/students?q=955550088").await;
    assert_eq!(found["total"], 1, "{found}");
    let reach = async |owner: &mut Browser, side: &str| {
        let to = json!({"scope": "oquvchilar", "ids": [id], "side": side});
        owner.send("POST", "/api/letters/reach", to).await.1
    };
    let (parents, pupil) = (reach(owner, "ota").await, reach(owner, "oquvchi").await);
    assert_ne!(parents, pupil, "buvisi ota-onalar qatorida");
    let mut granny = guest();
    let got = granny
        .send("POST", "/api/login/telegram", data(507, 0))
        .await;
    assert_eq!((got.0, &got.1["name"]), (OK, &json!("Buvisi")), "{}", got.1);
    let family = format!("/api/family/{id}");
    assert_eq!(granny.get(&family).await.0, OK);
    let gone = format!("/api/relatives/{}/remove", row["id"]);
    assert_eq!(granny.send("POST", &gone, json!({})).await.0, NO);
    assert_eq!(owner.send("POST", &gone, json!({})).await.0, OK);
    assert_ne!(granny.get(&family).await.0, OK);
    assert_ne!(reach(owner, "ota").await, parents);
}

async fn till(apps: &[Router; 2], owner: &mut Browser, s: &Study) {
    // O'z filiustoz: boshqa sinovlarning to'lovlari aralashmaydi.
    let body = json!({"name": "Kassustoz", "address": "", "map_url": "", "rooms": [{"id": null, "name": "1"}]});
    let place = owner.send("POST", "/api/branches", body).await.1;
    let (_, all) = owner.get("/api/branches").await;
    let mine = all.as_array().unwrap().iter().find(|b| b["id"] == place);
    let room = mine.unwrap()["rooms"][0]["id"].clone();
    let (_, roles) = owner.get("/api/roles").await;
    let list = roles.as_array().unwrap();
    let teaches = list.iter().find(|r| r["key"] == "teacher").unwrap()["id"].clone();
    let can =
        json!({"oquvchilar": 2, "guruhlar": 1, "tolovlar": 2, "kassa": 2, "moliya": 2, "arxiv": 2});
    let body = json!({"name": "Kassir", "note": "", "can": can});
    let counts = owner.send("POST", "/api/roles", body).await.1;
    let mut staff = vec![];
    for (name, phone, role) in [
        ("Kassa Ustoz", "974000001", &teaches),
        ("Kassa Xodim", "974000002", &counts),
    ] {
        let body = json!({"name": name, "phone": phone, "role_id": role, "branch_id": place, "password": "vaqtincha-1"});
        let (status, id) = owner.send("POST", "/api/staff", body).await;
        assert_eq!(status, OK, "{id}");
        staff.push(id);
    }
    let mut clerk = Browser::new(&apps[1], "10.7.0.1");
    assert_eq!(clerk.login("974000002", "vaqtincha-1").await, OK);
    let body = json!({"old": "vaqtincha-1", "new": PASSWORD});
    assert_eq!(clerk.send("POST", "/api/me/password", body).await.0, OK);
    let mut form = s.group("Kassa guruh", &staff[0], "05:00", "05:30", &room);
    form["branch_id"] = place.clone();
    let (status, group) = owner.send("POST", "/api/groups", form).await;
    assert_eq!(status, OK, "{group}");
    let body = json!({"name": "Kassa Bola", "phone": "974000003", "parent_name": "", "parent_phone": "", "group_id": group, "trial": false});
    let kid = owner.send("POST", "/api/students", body).await.1;

    let (_, lists) = owner.get("/api/lists").await;
    let methods: Vec<_> = lists
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["list"] == "methods")
        .collect();
    let cash = methods.iter().find(|i| i["key"] == "cash").unwrap()["id"].clone();
    let card = methods.iter().find(|i| i["key"].is_null()).unwrap()["id"].clone();
    let now = crm::timetable::today();
    let pay = |amount: i64, method: &Value, day: NaiveDate, back: bool, key: &str| json!({"student_id": kid, "group_id": group, "amount": amount, "method_id": method, "day": day, "note": "", "key": format!("kassa-{key}"), "back": back});
    let (_, first) = clerk
        .send(
            "POST",
            "/api/receipts",
            pay(1_000_000, &cash, now, false, "naqd"),
        )
        .await;
    // Karta kassaga tushmaydi.
    assert_eq!(
        clerk
            .send(
                "POST",
                "/api/receipts",
                pay(700_000, &card, now, false, "karta")
            )
            .await
            .0,
        OK
    );

    // Filial xodimi faqat o'z kassasini ko'radi va yopadi.
    let (_, tills) = clerk.get("/api/tills").await;
    assert_eq!(tills.as_array().unwrap().len(), 1, "{tills}");
    let look = |t: &Value| {
        [&t["opening"], &t["income"], &t["outgo"], &t["must"]].map(|x| x.as_i64().unwrap())
    };
    assert_eq!(look(&tills[0]), [0, 1_000_000, 0, 1_000_000]);
    assert!(owner.get("/api/tills").await.1.as_array().unwrap().len() > 1);
    let shut = |last: &Value, must: i64, counted: i64, handed: i64, note: &str| json!({"last_id": last, "must": must, "counted": counted, "handed": handed, "note": note});
    let uri = format!("/api/tills/{place}/close");
    let none = Value::Null;
    let good = shut(&none, 1_000_000, 1_000_000, 800_000, "");
    let other = format!("/api/tills/{}/close", s.here);
    assert_eq!(clerk.send("POST", &other, good.clone()).await.0, MISSING);
    let mut ustoz = Browser::new(&apps[0], "10.7.0.2");
    assert_eq!(ustoz.login("974000001", "vaqtincha-1").await, OK);
    let body = json!({"old": "vaqtincha-1", "new": PASSWORD});
    assert_eq!(ustoz.send("POST", "/api/me/password", body).await.0, OK);
    assert_eq!(ustoz.get("/api/tills").await.0, NO);
    assert_eq!(ustoz.get("/api/till-closes").await.0, NO);
    assert_eq!(ustoz.send("POST", &uri, good.clone()).await.0, NO);

    for (bad, status) in [
        (shut(&none, 1_000_000, 990_000, 0, " "), BAD), // farq sababsiz
        (shut(&none, 1_000_000, 1_000_000, 1_000_001, ""), BAD),
        (shut(&none, 1_000_000, -1, 0, "x"), BAD),
        (shut(&none, 1_000_000, 1_000_000, -5, ""), BAD),
        (shut(&none, 900_000, 900_000, 0, ""), CONFLICT), // eskirgan summa
        (shut(&json!(999_999), 1_000_000, 1_000_000, 0, ""), CONFLICT),
    ] {
        assert_eq!(
            clerk.send("POST", &uri, bad.clone()).await.0,
            status,
            "{bad}"
        );
    }
    assert_eq!(clerk.send("POST", &uri, good.clone()).await.0, OK);
    // Tugma ikki marta bosilsa, ikkinchisi yozilmaydi.
    assert_eq!(clerk.send("POST", &uri, good).await.0, CONFLICT);
    let mine = format!("/api/till-closes?branch={place}");
    let (_, closed) = clerk.get(&mine).await;
    assert_eq!(
        (&closed["total"], &closed["rows"][0]["diff"]),
        (&json!(1), &json!(0)),
        "{closed}"
    );

    // Yopilgandan keyin orqa sana bilan yozilgani va bekor qilingani keyingi yopishga tushadi.
    assert_eq!(
        clerk
            .send(
                "POST",
                "/api/receipts",
                pay(300_000, &cash, now - Days::new(5), false, "orqa")
            )
            .await
            .0,
        OK
    );
    let uri_back = format!("/api/receipts/{first}/cancel");
    assert_eq!(
        clerk
            .send("POST", &uri_back, json!({"reason": "adashildi"}))
            .await
            .0,
        OK
    );
    let (_, tills) = clerk.get("/api/tills").await;
    let t = &tills[0];
    assert_eq!(
        look(t),
        [200_000, 300_000, 1_000_000, -500_000],
        "manfiy ham ko'rinadi: {t}"
    );
    assert_eq!(
        clerk.get(&mine).await.1["rows"][0],
        closed["rows"][0],
        "yopilgani o'zgarmaydi"
    );
    let body = shut(
        &t["last_id"],
        -500_000,
        20_000,
        0,
        "bekor qilingan pul qaytarilmagan",
    );
    assert_eq!(clerk.send("POST", &uri, body).await.0, OK);
    let (_, tills) = clerk.get("/api/tills").await;
    assert_eq!(look(&tills[0]), [20_000, 0, 0, 20_000], "sanalgani qoladi");
    let (_, wrong) = clerk.get("/api/till-closes?wrong=true").await;
    assert_eq!(
        (&wrong["total"], &wrong["rows"][0]["diff"]),
        (&json!(1), &json!(520_000)),
        "{wrong}"
    );
    // Boshqa filialniki so'ralsa ham chiqmaydi.
    let (_, far) = clerk
        .get(&format!("/api/till-closes?branch={}", s.here))
        .await;
    assert_eq!(far["total"], 0);

    // --- xarajat ---
    let costs = lists.as_array().unwrap().iter();
    let kinds: Vec<_> = costs.filter(|i| i["list"] == "costs").collect();
    let wage = kinds.iter().find(|i| i["key"] == "salary").unwrap()["id"].clone();
    let rent = kinds.iter().find(|i| i["key"].is_null()).unwrap()["id"].clone();
    let cost = |amount: i64, cash: bool, at: &Value, key: &str| json!({"kind_id": rent, "amount": amount, "branch_id": at, "cash": cash, "day": now, "note": "suv", "key": format!("xarajat-{key}")});
    let post = "/api/expenses";
    let (_, one) = clerk
        .send("POST", post, cost(15_000, true, &place, "bir"))
        .await;
    let again = clerk
        .send("POST", post, cost(15_000, true, &place, "bir"))
        .await;
    assert_eq!(again, (OK, one.clone()), "ikki marta bosilsa ham bitta");
    assert_eq!(
        clerk
            .send("POST", post, cost(16_000, true, &place, "bir"))
            .await
            .0,
        CONFLICT
    );
    // Karta kassaga tegmaydi.
    assert_eq!(
        clerk
            .send("POST", post, cost(400_000, false, &place, "karta"))
            .await
            .0,
        OK
    );
    // Boshqa filial va umumiydan filial xodimi yoza olmaydi.
    assert_eq!(
        clerk
            .send("POST", post, cost(1_000, true, &s.here, "begona"))
            .await
            .0,
        NO
    );
    assert_eq!(
        clerk
            .send("POST", post, cost(1_000, false, &none, "umumiy"))
            .await
            .0,
        NO
    );
    assert_eq!(
        owner
            .send("POST", post, cost(1_000, true, &none, "kassasiz"))
            .await
            .0,
        BAD
    );
    let mut salary = cost(1_000, false, &place, "maosh");
    salary["kind_id"] = wage;
    assert_eq!(owner.send("POST", post, salary).await.0, BAD);
    let mut early = cost(1_000, false, &place, "ertaga");
    early["day"] = json!(now + Days::new(1));
    assert_eq!(owner.send("POST", post, early).await.0, BAD);
    let (status, _) = owner
        .send("POST", post, cost(77_000, false, &none, "umumiy"))
        .await;
    assert_eq!(status, OK);
    for uri in ["/api/expenses", "/api/finance"] {
        assert_eq!(ustoz.get(uri).await.0, NO);
    }
    let (_, tills) = clerk.get("/api/tills").await;
    let t = tills[0].clone();
    assert_eq!(
        (&t["spent"], &t["must"]),
        (&json!(15_000), &json!(5_000)),
        "{t}"
    );
    // Sanayotganda xarajat yozilsa, eski summa bilan yopilmaydi.
    let stale = shut(&t["last_id"], 20_000, 20_000, 0, "");
    assert_eq!(clerk.send("POST", &uri, stale).await.0, CONFLICT);
    let body = shut(&t["last_id"], 5_000, 5_000, 0, "");
    assert_eq!(clerk.send("POST", &uri, body).await.0, OK);
    let (_, closed) = clerk.get(&mine).await;
    assert_eq!(closed["rows"][0]["spent"], 15_000);
    // Yopilgandan keyin bekor qilinsa, pul keyingi hisobga qaytadi.
    let undo = format!("/api/expenses/{one}/cancel");
    assert_eq!(
        clerk.send("POST", &undo, json!({"reason": " "})).await.0,
        BAD
    );
    assert_eq!(
        clerk.send("POST", &undo, json!({"reason": "xato"})).await.0,
        OK
    );
    assert_eq!(
        clerk.send("POST", &undo, json!({"reason": "xato"})).await.0,
        CONFLICT
    );
    let (_, tills) = clerk.get("/api/tills").await;
    let t = &tills[0];
    assert_eq!(
        (&t["spent"], &t["must"]),
        (&json!(-15_000), &json!(20_000)),
        "{t}"
    );
    assert_eq!(clerk.get(&mine).await.1["rows"][0], closed["rows"][0]);

    let (_, list) = clerk.get("/api/expenses").await;
    assert_eq!(
        (&list["total"], &list["sum"]),
        (&json!(3), &json!(400_000)),
        "{list}"
    );
    let (_, own) = clerk.get("/api/finance").await;
    // Naqd 1 000 000 bekor bo'lgan: karta 700 000 va orqa sanali 300 000 qoladi.
    let half: i64 = [("orqa", now - Days::new(5), 300_000)]
        .iter()
        .filter(|x| x.1.month() == now.month())
        .map(|x| x.2)
        .sum();
    let m = &own["months"][0];
    assert_eq!(
        (&m["income"], &m["spent"]),
        (&json!(700_000 + half), &json!(400_000)),
        "{own}"
    );
    assert_eq!(own["months"].as_array().unwrap().len(), 6);
    assert_eq!(own["kinds"], json!([{"kind_id": rent, "sum": 400_000}]));
    assert_eq!(own["shared"], 0, "umumiysi filial xodimiga ko'rinmaydi");
    let (_, whole) = owner.get(&format!("/api/finance?branch={place}")).await;
    assert_eq!(
        (&whole["months"], &whole["shared"]),
        (&own["months"], &json!(77_000))
    );

    // --- Qabul xodimi: kassadan xarajat yozadi, foyda va qolgan xarajatni ko'rmaydi ---
    let can = json!({"tolovlar": 2, "kassa": 2, "arxiv": 2});
    let mut desk = hire(apps, owner, "Kassa Qabul", "974000004", can, &place).await;
    let write = cost(12_000, true, &place, "qabul");
    let (status, id) = desk.send("POST", post, write).await;
    assert_eq!(status, OK, "{id}");
    for body in [
        cost(1_000, false, &place, "qabul-karta"),
        cost(1_000, true, &s.here, "qabul-begona"),
    ] {
        assert_eq!(desk.send("POST", post, body).await.0, NO);
    }
    let (_, list) = desk.get("/api/expenses").await;
    // Naqd va uning bekori, endi yozgani. Kartadagi 400 000 yo'q.
    assert_eq!(
        (&list["total"], &list["sum"]),
        (&json!(3), &json!(12_000)),
        "{list}"
    );
    let undo = format!("/api/expenses/{id}/cancel");
    let body = json!({"reason": "xato"});
    assert_eq!(desk.send("POST", &undo, body.clone()).await.0, NO);
    for uri in ["/api/finance", "/api/wages"] {
        assert_eq!(desk.get(uri).await.0, NO);
    }
    // To'lov yonida guruh nomi chiqadi, jurnali esa yopiq.
    let (status, groups) = desk.get("/api/groups").await;
    assert_eq!((status, groups[0]["id"].clone()), (OK, group.clone()));
    let journal = format!("/api/groups/{group}/journal?from={now}&to={now}");
    assert_eq!(desk.get(&journal).await.0, NO);
    assert_eq!(owner.send("POST", &undo, body).await.0, OK);
}

/// Arxivdan butunlay o'chirish: faqat rahbar, faqat tarixi yo'q yozuv.
async fn erasing(db: &DatabaseConnection, apps: &[Router; 2], owner: &mut Browser, s: &Study) {
    use crm::entity::{lesson, receipt};
    let uri = "/api/erase";
    let it = |what: &str, id: &Value| json!({"what": what, "id": id});
    let shut = json!({"archived": true});
    let (_, roles) = owner.get("/api/roles").await;
    let role = |key: &str| {
        let mut all = roles.as_array().unwrap().iter();
        all.find(|r| r["key"] == key).unwrap()["id"].clone()
    };
    let wrong = json!({"name": "Xato Xodim", "phone": "978000001", "role_id": role("teacher"), "branch_id": s.here, "password": PASSWORD, "shares": false});
    let (_, person) = owner.send("POST", "/api/staff", wrong.clone()).await;
    let mut plan = s.group("Xato guruh", &person, "04:00", "04:30", &s.rooms[1]);
    plan["plan"]["days"] = json!([7]);
    let (status, group) = owner.send("POST", "/api/groups", plan).await;
    assert_eq!(status, OK, "{group}");
    let kid = json!({"name": "Xato Bola", "phone": "978000002", "parent_name": "", "parent_phone": "", "group_id": group, "trial": false});
    let (status, kid) = owner.send("POST", "/api/students", kid).await;
    assert_eq!(status, OK, "{kid}");
    let note = format!("/api/students/{kid}/notes");
    owner.send("POST", &note, json!({"text": "izoh"})).await;
    let kin = format!("/api/students/{kid}/relatives");
    let body = json!({"name": "Buvisi", "phone": "978000003"});
    assert_eq!(owner.send("POST", &kin, body).await.0, OK);
    // Arxivga solinmagani o'chmaydi, o'chirish faqat rahbarning ishi.
    assert_eq!(
        owner.send("POST", uri, it("oquvchi", &kid)).await.0,
        MISSING
    );
    let can = json!({"oquvchilar": 2, "guruhlar": 2, "arxiv": 2, "telefon": 2});
    let mut clerk = hire(apps, owner, "Arxivchi", "978000009", can, &Value::Null).await;
    assert_eq!(clerk.send("POST", uri, it("oquvchi", &kid)).await.0, NO);
    for (what, path, id) in [
        ("oquvchi", "students", &kid),
        ("guruh", "groups", &group),
        ("xodim", "staff", &person),
    ] {
        let to = format!("/api/{path}/{id}/archive");
        let got = owner.send("POST", &to, shut.clone()).await;
        assert_eq!(got.0, OK, "{what} {}", got.1);
        if what == "guruh" {
            // Nomida guruhi bor xodim turadi.
            let sql =
                format!("UPDATE staff SET archived_at = CURRENT_TIMESTAMP WHERE id = {person}");
            db.execute_unprepared(&sql).await.unwrap();
            let got = owner.send("POST", uri, it("xodim", &person)).await;
            assert_eq!(got.0, CONFLICT, "{}", got.1);
        }
        let got = owner.send("POST", uri, it(what, id)).await;
        assert_eq!(got.0, OK, "{what} {}", got.1);
        assert_eq!(owner.send("POST", uri, it(what, id)).await.0, MISSING);
    }
    // Raqami bo'shadi: shu odam qaytadan olinadi.
    assert_eq!(owner.send("POST", "/api/staff", wrong).await.0, OK);
    let (_, log) = owner.get("/api/audit?q=Xato%20Bola").await;
    assert_eq!(log["rows"][0]["kind"], "erase", "{log}");

    // Puli yoki darsi bori arxivda qoladi, hech bir yozuvi yo'qolmaydi.
    let paid = receipt::Entity::find().one(db).await.unwrap().unwrap();
    let held = lesson::Entity::find().one(db).await.unwrap().unwrap();
    for (what, table, id) in [
        ("oquvchi", "student", paid.student_id),
        ("guruh", "study_group", held.group_id),
        ("filial", "branch", paid.branch_id),
    ] {
        let set = async |value: &str| {
            let sql = format!("UPDATE {table} SET archived_at = {value} WHERE id = {id}");
            db.execute_unprepared(&sql).await.unwrap();
        };
        set("CURRENT_TIMESTAMP").await;
        let got = owner.send("POST", uri, it(what, &json!(id))).await;
        assert_eq!(got.0, CONFLICT, "{what} {}", got.1);
        assert!(got.1.to_string().contains("arxivda qoladi"), "{}", got.1);
        set("NULL").await;
    }
    let owner_role = it("rol", &role("owner"));
    assert_eq!(owner.send("POST", uri, owner_role).await.0, MISSING);
}

async fn student_id(db: &DatabaseConnection, name: &str) -> i64 {
    use crm::entity::student;
    let row = student::Entity::find().filter(student::Column::Name.eq(name));
    row.one(db).await.unwrap().unwrap().id
}
/// To'lov eslatmasi, yopilmagan kassa va kunlik hisobot. Kassustoz filialida yopilmagan harakat `till` dan qolgan.
async fn nudges(db: &DatabaseConnection, owner: &mut Browser) {
    use crm::{bot::Bot, nudge};
    let (fake, url) = Fake::start().await;
    let bot = Bot::new(&url, "TOKEN", Some(-100)).unwrap();
    let today = crm::timetable::today();
    let at = |n: i64, time: &str| {
        let day = today + chrono::Duration::days(n);
        let local = format!("{day}T{time}:00+05:00");
        local.parse::<chrono::DateTime<chrono::Utc>>().unwrap()
    };
    // Shu odamga ketganlari
    let sent = |chat: i64| {
        let calls = fake.calls.lock().unwrap();
        let own = calls
            .iter()
            .filter(|c| c.1.contains(&format!("\r\n\r\n{chat}\r\n")));
        own.map(|c| c.1.clone()).collect::<Vec<_>>()
    };
    let clear = || fake.calls.lock().unwrap().clear();

    let kid = async |owner: &mut Browser, name: &str, phone: &str| {
        let body = json!({"name": name, "phone": phone, "parent_name": "", "parent_phone": "977000009", "group_id": null, "trial": false});
        let (status, id) = owner.send("POST", "/api/students", body).await;
        assert_eq!(status, OK, "{id}");
        id.as_i64().unwrap()
    };
    let first = kid(owner, "Eslatma Bir", "977000001").await;
    let second = kid(owner, "Eslatma Ikki", "").await;
    let charge = async |id: i64, month: &str, amount: i64, due: i64| {
        let due = today + chrono::Duration::days(due);
        let sql = format!(
            "INSERT INTO charge (student_id, group_id, month, price, lessons, of_lessons, amount, discount, due) \
             SELECT {id}, id, '{month}', {amount}, 1, 1, {amount}, 0, '{due}' FROM study_group WHERE name = 'Kassa guruh'"
        );
        db.execute_unprepared(&sql).await.unwrap();
    };
    charge(first, "2020-01-01", 310_000, 5).await;
    for (chat, phone) in [
        (701, "977000009"), // ota-ona
        (702, "977000001"), // o'quvchining o'zi
        (703, "974000002"), // kassir
        (704, "900000001"), // rahbar
    ] {
        let sql = format!(
            "INSERT INTO chat (telegram_id, phone, linked_at) VALUES ({chat}, '{phone}', '2026-01-01 00:00:00+00:00')"
        );
        db.execute_unprepared(&sql).await.unwrap();
    }
    let debts = async |n: i64, time: &str| {
        clear();
        nudge::debts(db, &bot, at(n, time)).await.unwrap();
        assert!(sent(702).is_empty(), "qarz o'quvchining o'ziga bormaydi");
        sent(701)
    };
    // Muddatga 5 kun bor, keyin 3 kun qoladi. Kechasi bezovta qilinmaydi.
    assert!(debts(0, "10:00").await.is_empty());
    assert!(debts(2, "09:59").await.is_empty());
    let wait =
        json!({"ok": false, "description": "Too Many Requests", "parameters": {"retry_after": 7}});
    // Navbat boshqa odamniki bo'lishi mumkin: hammasiga band deb javob beramiz.
    *fake.next.lock().unwrap() = Some(wait);
    assert!(nudge::debts(db, &bot, at(2, "10:00")).await.is_err());
    let got = debts(2, "10:01").await;
    assert_eq!(got.len(), 1, "{got:?}");
    let due = (today + chrono::Duration::days(5)).format("%d.%m.%Y");
    assert!(
        got[0].contains(&format!("310 000 so'm, {due} gacha")),
        "{got:?}"
    );
    assert!(!got[0].contains("o'tgan") && !got[0].contains("Ikki"));
    assert!(debts(2, "10:02").await.is_empty());
    assert!(debts(3, "10:00").await.is_empty());
    // Ikkinchi farzandning muddati o'tgan: bitta xabarda ikkalasi, keyin haftada bir.
    charge(second, "2020-01-01", 250_000, -1).await;
    let got = debts(4, "10:00").await;
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(
        got[0].contains("250 000 so'm, muddati o'tgan")
            && got[0].contains("Farzandingiz: Eslatma Bir"),
        "{got:?}"
    );
    assert!(debts(10, "10:00").await.is_empty());
    assert_eq!(debts(11, "10:00").await.len(), 1);
    // To'landi: qayta so'ralmaydi.
    let sql = format!("DELETE FROM charge WHERE student_id IN ({first}, {second})");
    db.execute_unprepared(&sql).await.unwrap();
    assert!(debts(18, "10:00").await.is_empty());

    let tills = async |n: i64, time: &str| {
        clear();
        nudge::tills(db, &bot, at(n, time)).await.unwrap();
        let about = |chat| {
            let list = sent(chat);
            list.iter().filter(|t| t.contains("Kassustoz")).count()
        };
        (about(703), about(704))
    };
    assert_eq!(tills(0, "19:59").await, (0, 0));
    assert_eq!(tills(0, "20:00").await, (1, 0));
    assert_eq!(tills(0, "20:01").await, (0, 0));
    // Kassir botga ulanmagan: rahbar biladi.
    let sql = "DELETE FROM chat WHERE telegram_id = 703";
    db.execute_unprepared(sql).await.unwrap();
    assert_eq!(tills(1, "20:00").await, (0, 1));

    // Muzlatishning oxirgi kuni ertaga: ota-onaga va rahbarga, bir marta. O'quvchining o'ziga emas.
    let sql = "SELECT id FROM study_group WHERE name = 'Kassa guruh'";
    let row = sea_orm::Statement::from_string(db.get_database_backend(), sql);
    let g: i64 = db
        .query_one_raw(row)
        .await
        .unwrap()
        .unwrap()
        .try_get("", "id")
        .unwrap();
    let body = json!({"group_id": g, "trial": false});
    let uri = format!("/api/students/{first}/enrolls");
    let (status, why) = owner.send("POST", &uri, body).await;
    assert_eq!(status, OK, "{why}");
    let (_, page) = owner.get(&format!("/api/students/{first}")).await;
    let (_, lists) = owner.get("/api/lists").await;
    let mut kinds = lists.as_array().unwrap().iter();
    let kind = kinds.find(|x| x["list"] == "pauses").unwrap()["id"].clone();
    let uri = format!("/api/enrolls/{}/pause", page["enrolls"][0]["id"]);
    let last = today + chrono::Duration::days(4);
    let body = json!({"from": today, "to": last, "kind_id": kind});
    let (status, why) = owner.send("POST", &uri, body).await;
    assert_eq!(status, OK, "{why}");
    let thaws = async |n: i64, time: &str| {
        clear();
        nudge::thaws(db, &bot, at(n, time)).await.unwrap();
        assert!(sent(702).is_empty());
        (sent(701), sent(704))
    };
    assert_eq!(thaws(2, "10:00").await, (vec![], vec![]));
    assert_eq!(thaws(3, "09:59").await, (vec![], vec![]));
    let (parent, boss) = thaws(3, "10:00").await;
    let back = (last + chrono::Duration::days(1)).format("%d.%m.%Y");
    assert!(
        parent.len() == 1
            && parent[0].contains("Farzandingiz: Eslatma Bir")
            && parent[0].contains(&format!("{back} kunidan kutamiz")),
        "{parent:?}"
    );
    assert!(
        boss.len() == 1 && boss[0].contains("Muzlatish tugayapti"),
        "{boss:?}"
    );
    assert_eq!(thaws(3, "10:01").await, (vec![], vec![]));
    assert_eq!(thaws(4, "10:00").await, (vec![], vec![]));

    // Kunlik hisobot guruhga, bir marta.
    let report = async |time: &str| {
        clear();
        bot.report(db, at(0, time)).await.unwrap();
        sent(-100)
    };
    assert!(report("20:59").await.is_empty());
    let got = report("21:00").await;
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(
        got[0].contains("Kunlik hisobot") && got[0].contains("Kassustoz"),
        "{got:?}"
    );
    assert!(report("21:01").await.is_empty());
    // Maosh summasi hisobotdan bilinmaydi, hech narsa bo'lmagan kunda hisobot yo'q.
    let text = nudge::report(db, at(0, "21:00")).await.unwrap().unwrap();
    let wage = "INSERT INTO expense (kind_id, amount, cash, day, note, paid_to, paid_month, key, staff_id, who, at) \
        SELECT kind_id, 987000, cash, day, '', staff_id, day, 'eslatma-maosh', staff_id, who, at FROM expense WHERE id = (SELECT MAX(id) FROM expense)";
    db.execute_unprepared(wage).await.unwrap();
    let after = nudge::report(db, at(0, "21:00")).await.unwrap().unwrap();
    assert_eq!(text, after);
    let sql = "DELETE FROM expense WHERE key = 'eslatma-maosh'";
    db.execute_unprepared(sql).await.unwrap();
    // Kelmaganlar ismi bilan chiqadi, davomatsiz kun ham hisobotni yiqitmaydi.
    let gone = crm::entity::mark::Entity::find()
        .filter(crm::entity::mark::Column::Came.eq(crm::entity::mark::Came::Kelmadi))
        .all(db)
        .await
        .unwrap();
    let mut seen = false;
    for day in gone
        .iter()
        .map(|m| m.day)
        .collect::<std::collections::BTreeSet<_>>()
    {
        let n = (day - today).num_days();
        let text = nudge::report(db, at(n, "21:00"))
            .await
            .unwrap()
            .unwrap_or_default();
        if let Some((_, after)) = text.split_once("❌ Kelmadi: ") {
            let name = after.lines().nth(1).unwrap_or_default();
            assert!(name.starts_with("    ") && name.ends_with(')'), "{text}");
            seen = true;
        }
    }
    assert!(seen, "kelmagan o'quvchi bor kun topilmadi");
    let old = nudge::report(db, at(-3000, "21:00")).await.unwrap();
    assert_eq!(old, None);
    let sql = "DELETE FROM chat WHERE telegram_id > 700 AND telegram_id < 705";
    db.execute_unprepared(sql).await.unwrap();
}

async fn wages(db: &DatabaseConnection, apps: &[Router; 2], owner: &mut Browser) {
    let body = json!({"name": "Maoshxona", "address": "", "map_url": "", "rooms": [{"id": null, "name": "1"}, {"id": null, "name": "2"}]});
    let place = owner.send("POST", "/api/branches", body).await.1;
    let (_, all) = owner.get("/api/branches").await;
    let mine = all.as_array().unwrap().iter().find(|b| b["id"] == place);
    let rooms = mine.unwrap()["rooms"].clone();
    let (_, roles) = owner.get("/api/roles").await;
    let role = |name: &str| {
        let mut list = roles.as_array().unwrap().iter();
        list.find(|r| r["key"] == name || r["name"] == name)
            .unwrap()["id"]
            .clone()
    };
    let can = json!({"moliya": 2, "maosh": 2, "kassa": 2, "arxiv": 2});
    let body = json!({"name": "Maoshchi", "note": "", "can": can});
    let pays = owner.send("POST", "/api/roles", body).await.1;
    let body = json!({"name": "Tarixchi", "note": "", "can": {"tarix": 2, "moliya": 2}});
    let reads = owner.send("POST", "/api/roles", body).await.1;
    let mut ids = vec![];
    let mut browsers = vec![];
    for (i, (name, role, branch)) in [
        ("Maosh Bir", role("teacher"), &place),
        ("Maosh Ikki", role("teacher"), &place),
        ("Maosh Beradi", pays, &place),
        ("Maosh Kormaydi", role("Kassir"), &place),
        ("Maosh Tarix", reads, &Value::Null),
    ]
    .into_iter()
    .enumerate()
    {
        let phone = format!("97500000{i}");
        let body = json!({"name": name, "phone": phone, "role_id": role, "branch_id": branch, "password": "vaqtincha-1"});
        let (status, id) = owner.send("POST", "/api/staff", body).await;
        assert_eq!(status, OK, "{id}");
        let mut b = Browser::new(&apps[i % 2], "10.8.0.1");
        assert_eq!(b.login(&phone, "vaqtincha-1").await, OK);
        let body = json!({"old": "vaqtincha-1", "new": PASSWORD});
        assert_eq!(b.send("POST", "/api/me/password", body).await.0, OK);
        ids.push(id);
        browsers.push(b);
    }
    let [one, two, payer, _, _] = &ids[..] else {
        panic!()
    };
    let [ustoz, _, clerk, blind, reader] = &mut browsers[..] else {
        panic!()
    };

    // Ikki guruh: birida davomat, ikkinchisida faqat vazifa.
    let now = crm::timetable::today();
    let month = now.with_day(1).unwrap();
    let group = |name: &str, teacher: &Value, room: usize| {
        json!({"name": name, "course_id": null, "branch_id": place, "teacher_id": teacher, "price": 300_000, "capacity": 12,
            "plan": {"from": now, "days": [1, 2, 3, 4, 5, 6, 7], "start": if room == 0 { "05:00" } else { "06:00" }, "end": if room == 0 { "05:30" } else { "06:30" }, "room_id": rooms[room]["id"]}})
    };
    let (status, held) = owner
        .send("POST", "/api/groups", group("Maosh A", one, 0))
        .await;
    assert_eq!(status, OK, "{held}");
    let (status, idle) = owner
        .send("POST", "/api/groups", group("Maosh B", one, 1))
        .await;
    assert_eq!(status, OK, "{idle}");
    let body = json!({"name": "Maosh Bola", "phone": "975000009", "parent_name": "", "parent_phone": "", "group_id": held, "trial": false});
    let kid = owner.send("POST", "/api/students", body).await.1;
    let (_, page) = owner.get(&format!("/api/students/{kid}")).await;
    let enroll = page["enrolls"][0]["id"].clone();
    let body =
        json!({"day": now, "items": [{"enroll_id": enroll, "came": "kelmadi", "reason": ""}]});
    let uri = format!("/api/groups/{held}/marks");
    assert_eq!(owner.send("PUT", &uri, body).await.0, OK);
    let uri = format!("/api/groups/{idle}/homework");
    assert_eq!(
        owner
            .send("PUT", &uri, json!({"day": now, "text": "mashq"}))
            .await
            .0,
        OK
    );

    // Stavkani faqat rahbar qo'yadi.
    let rate = format!("/api/wages/{one}/rate");
    let each = json!({"kind": "lesson", "value": 50_000});
    assert_eq!(clerk.send("PUT", &rate, each.clone()).await.0, NO);
    for bad in [
        json!({"kind": "percent", "value": 101}),
        json!({"kind": "lesson", "value": 0}),
    ] {
        assert_eq!(owner.send("PUT", &rate, bad).await.0, BAD);
    }
    assert_eq!(owner.send("PUT", &rate, each.clone()).await.0, OK);
    let own = format!("/api/wages/{one}");
    let (_, w) = clerk.get(&own).await;
    let m = &w["months"][0];
    assert_eq!(
        (&m["lessons"], &m["amount"], &m["money"]),
        (&json!(1), &json!(50_000), &json!(0)),
        "vazifaning o'zi dars emas: {w}"
    );
    assert_eq!(
        w["groups"],
        json!([{"name": "Maosh A", "lessons": 1, "money": 0}])
    );
    // Botdagi «Maoshim»: stavkasi borga ko'rinadi, boshqaga emas.
    let bot = async |phone: &str| {
        let who = crm::panel::Person::find(db, phone).await.unwrap();
        let menu = who.menu().to_string().contains("Maoshim");
        (menu, who.answer(db, "Maoshim").await.unwrap())
    };
    let (menu, text) = bot("975000000").await;
    let text = text.unwrap();
    assert!(
        menu && text.contains("Hisoblandi: 50 000 so'm") && text.contains("Qoldi: 50 000 so'm"),
        "{text}"
    );
    assert_eq!(bot("975000001").await, (false, None));

    // O'rniga boshqasi kirsa, dars puli o'shanga o'tadi. Keyingi tuzatish uni qaytarib yubormaydi.
    let taught = format!("/api/groups/{held}/taught");
    let by = |id: &Value| json!({"day": now, "teacher_id": id});
    assert_eq!(clerk.send("PUT", &taught, by(two)).await.0, NO);
    let far = {
        let (_, all) = owner.get("/api/staff").await;
        let mut all = all.as_array().unwrap().iter();
        all.find(|p| p["name"] == "Kassa Ustoz").unwrap()["id"].clone()
    };
    assert_eq!(owner.send("PUT", &taught, by(&far)).await.0, BAD);
    let empty = format!("/api/groups/{idle}/taught");
    assert_eq!(owner.send("PUT", &empty, by(two)).await.0, CONFLICT);
    assert_eq!(owner.send("PUT", &taught, by(two)).await.0, OK);
    let body = json!({"day": now, "items": [{"enroll_id": enroll, "came": "keldi", "reason": ""}]});
    let uri = format!("/api/groups/{held}/marks");
    assert_eq!(owner.send("PUT", &uri, body).await.0, OK);
    let (_, book) = owner
        .get(&format!("/api/groups/{held}/journal?from={now}&to={now}"))
        .await;
    assert_eq!(
        (&book["days"][0]["taught_by"], &book["days"][0]["teacher"]),
        (two, &json!("Maosh Ikki")),
        "{book}"
    );
    for (id, lessons) in [(one, 0), (two, 1)] {
        let (_, w) = owner.get(&format!("/api/wages/{id}")).await;
        assert_eq!(w["months"][0]["lessons"], lessons, "{w}");
    }
    assert_eq!(owner.send("PUT", &taught, by(one)).await.0, OK);

    // Foiz: pul tushgan paytdagi o'qituvchiniki, guruh keyin boshqaga o'tsa ham.
    let (_, lists) = owner.get("/api/lists").await;
    let cash = lists.as_array().unwrap().iter();
    let cash = cash.clone().find(|i| i["key"] == "cash").unwrap()["id"].clone();
    let pay = |amount: i64, key: &str| json!({"student_id": kid, "group_id": held, "amount": amount, "method_id": cash, "day": now, "note": "", "key": format!("maosh-{key}"), "back": false});
    let (_, first) = owner
        .send("POST", "/api/receipts", pay(300_000, "bir"))
        .await;
    let uri = format!("/api/groups/{held}");
    let mut moved = group("Maosh A", two, 0);
    moved["reprice"] = json!(false);
    let (status, text) = owner.send("PUT", &uri, moved).await;
    assert_eq!(status, OK, "{text}");
    assert_eq!(
        owner
            .send("POST", "/api/receipts", pay(100_000, "ikki"))
            .await
            .0,
        OK
    );
    let part = json!({"kind": "percent", "value": 40});
    for id in [one, two] {
        let uri = format!("/api/wages/{id}/rate");
        assert_eq!(owner.send("PUT", &uri, part.clone()).await.0, OK);
    }
    let sum = async |b: &mut Browser, id: &Value| {
        let (_, list) = b.get("/api/wages").await;
        let row = list.as_array().unwrap().iter().find(|r| r["id"] == *id);
        row.map(|r| r["now"]["amount"].clone())
    };
    assert_eq!(sum(clerk, one).await, Some(json!(120_000)));
    assert_eq!(sum(clerk, two).await, Some(json!(40_000)));
    // Bekor qilingani o'sha o'qituvchidan ayiriladi.
    let uri = format!("/api/receipts/{first}/cancel");
    assert_eq!(
        owner.send("POST", &uri, json!({"reason": "xato"})).await.0,
        OK
    );
    assert_eq!(sum(clerk, one).await, Some(json!(0)));
    assert_eq!(sum(clerk, two).await, Some(json!(40_000)));
    assert_eq!(owner.send("PUT", &rate, each).await.0, OK);

    // Kim ko'radi: o'qituvchi faqat o'zinikini, ruxsatsiz hech kim, filial xodimi o'z filialini.
    let (_, list) = ustoz.get("/api/wages").await;
    assert_eq!(
        (list.as_array().unwrap().len(), &list[0]["id"]),
        (1, one),
        "{list}"
    );
    assert_eq!(ustoz.get(&own).await.0, OK);
    assert_eq!(ustoz.get(&format!("/api/wages/{two}")).await.0, MISSING);
    assert_eq!(blind.get("/api/wages").await.0, NO);
    assert_eq!(blind.get(&own).await.0, NO);
    let (_, list) = clerk.get("/api/wages").await;
    let far = |r: &Value| r["branch_id"] != place;
    assert!(!list.as_array().unwrap().iter().any(far), "{list}");

    // --- berish ---
    let give = |amount: i64, key: &str| json!({"month": month, "amount": amount, "cash": true, "branch_id": place, "day": now, "note": "", "key": format!("maosh-berish-{key}")});
    let uri = format!("{own}/pay");
    assert_eq!(ustoz.send("POST", &uri, give(1_000, "ozi")).await.0, NO);
    assert_eq!(blind.send("POST", &uri, give(1_000, "yoq")).await.0, NO);
    let to_self = format!("/api/wages/{payer}/pay");
    assert_eq!(
        clerk.send("POST", &to_self, give(1_000, "oziga")).await.0,
        NO
    );
    let (status, given) = clerk.send("POST", &uri, give(30_000, "bir")).await;
    assert_eq!(status, OK, "{given}");
    let again = clerk.send("POST", &uri, give(30_000, "bir")).await;
    assert_eq!(again, (OK, given.clone()), "ikki marta bosilsa ham bitta");
    let other = format!("/api/wages/{two}/pay");
    assert_eq!(
        clerk.send("POST", &other, give(30_000, "bir")).await.0,
        CONFLICT
    );
    let mut later = give(1_000, "kelasi");
    later["month"] = json!(month + chrono::Months::new(1));
    assert_eq!(clerk.send("POST", &uri, later).await.0, BAD);
    let (_, w) = clerk.get(&own).await;
    assert_eq!(
        (&w["months"][0]["paid"], &w["payouts"][0]["amount"]),
        (&json!(30_000), &json!(30_000)),
        "{w}"
    );
    // Maosh huquqi yo'q odam: ro'yxatda ham, jamida ham, tarixda ham ko'rmaydi. Kassa esa to'g'ri chiqadi.
    let cancel = format!("/api/expenses/{given}/cancel");
    let why = json!({"reason": "xato"});
    assert_eq!(blind.send("POST", &cancel, why.clone()).await.0, MISSING);
    for (b, spent) in [(&mut *blind, 0), (&mut *clerk, 30_000)] {
        let (_, list) = b.get("/api/expenses").await;
        assert_eq!(list["sum"], spent, "{list}");
        let (_, f) = b.get("/api/finance").await;
        assert_eq!(f["months"][0]["spent"], spent, "{f}");
        assert_eq!(f["kinds"].as_array().unwrap().len(), usize::from(spent > 0));
        let (_, tills) = b.get("/api/tills").await;
        assert_eq!(tills[0]["spent"], 30_000, "{tills}");
    }
    let (_, seen) = reader.get("/api/audit?q=Maosh%20berildi").await;
    assert_eq!(seen["total"], 0, "{seen}");
    let (_, seen) = owner.get("/api/audit?q=Maosh%20berildi").await;
    assert_eq!(seen["total"], 1, "{seen}");
    assert_eq!(clerk.send("POST", &cancel, why).await.0, OK);
    let (_, w) = clerk.get(&own).await;
    assert_eq!(
        (&w["months"][0]["paid"], &w["payouts"][0]["cancelled"]),
        (&json!(0), &json!(true))
    );
    // O'ziga berilganini o'zi bekor qila olmaydi.
    let mut card = give(20_000, "beruvchi");
    card["cash"] = json!(false);
    let (_, his) = owner.send("POST", &to_self, card).await;
    let undo = format!("/api/expenses/{his}/cancel");
    let why = json!({"reason": "xato"});
    assert_eq!(clerk.send("POST", &undo, why).await.0, NO);
    // Umumiy (filialsiz) maosh ham `shared` orqali chiqib ketmaydi.
    let boss = format!("/api/wages/{}/pay", ids[4]);
    let mut card = give(55_000, "karta");
    card["cash"] = json!(false);
    assert_eq!(owner.send("POST", &boss, card).await.0, OK);
    let uri = format!("/api/finance?branch={place}");
    let (_, open) = owner.get(&uri).await;
    let (_, shut) = reader.get(&uri).await;
    let gap = open["shared"].as_i64().unwrap() - shut["shared"].as_i64().unwrap();
    assert_eq!(gap, 55_000);

    // --- oyni yopish: darsni o'tgan oyga suramiz ---
    let last = month - chrono::Months::new(1);
    let mid = last + Days::new(14);
    db.execute_unprepared(&format!(
        "UPDATE lesson SET day = '{mid}' WHERE group_id = {held}"
    ))
    .await
    .unwrap();
    let shut = format!("{own}/close");
    let close = |m: NaiveDate, amount: i64, extra: i64, note: &str| json!({"month": m, "amount": amount, "extra": extra, "note": note});
    for (bad, status) in [
        (close(month, 0, 0, ""), BAD), // oy tugamagan
        (close(last, 40_000, 0, ""), CONFLICT),
        (close(last, 50_000, 5_000, " "), BAD),
    ] {
        assert_eq!(
            clerk.send("POST", &shut, bad.clone()).await.0,
            status,
            "{bad}"
        );
    }
    let good = close(last, 50_000, -5_000, "kechikkan");
    assert_eq!(ustoz.send("POST", &shut, good.clone()).await.0, NO);
    assert_eq!(clerk.send("POST", &shut, good.clone()).await.0, OK);
    assert_eq!(clerk.send("POST", &shut, good).await.0, CONFLICT);
    let look = async |b: &mut Browser| {
        let (_, list) = b.get(&format!("/api/wages?month={last}")).await;
        let mut rows = list.as_array().unwrap().iter();
        rows.find(|r| r["id"] == *one).unwrap()["now"].clone()
    };
    let before = look(clerk).await;
    assert_eq!(
        (&before["closed"], &before["extra"], &before["late"]),
        (&json!(true), &json!(-5_000), &json!(0)),
        "{before}"
    );
    // Botda ham ushlanma ko'rinadi va qoldiqdan ayiriladi.
    let who = crm::entity::staff::Entity::find_by_id(one.as_i64().unwrap());
    let who = who.one(db).await.unwrap().unwrap();
    let told = crm::wage::told(db, &who).await.unwrap();
    let paid = before["paid"].as_i64().unwrap();
    let left = format!(": {}so'm", (45_000 - paid).abs());
    assert!(
        told.contains("Ushlab qolindi: 5 000 so'm. kechikkan")
            && told.replace(' ', "").contains(&left.replace(' ', "")),
        "{told}"
    );
    // Yangi stavka, orqa sanali dars va to'lov yopilgan oyni o'zgartirmaydi, faqat farqi ko'rinadi.
    let body = json!({"kind": "lesson", "value": 90_000});
    assert_eq!(owner.send("PUT", &rate, body).await.0, OK);
    let sql = format!(
        "UPDATE lesson SET day = '{mid}', teacher_id = {one} WHERE group_id = {idle}; \
         INSERT INTO mark (lesson_id, enroll_id, day, came, reason, remark, who, at) \
         SELECT id, {enroll}, day, 'keldi', '', '', 'sinov', '2026-01-01 00:00:00+00:00' FROM lesson WHERE group_id = {idle}; \
         UPDATE receipt SET day = '{mid}', teacher_id = {one} WHERE group_id = {held}"
    );
    db.execute_unprepared(&sql).await.unwrap();
    let mut after = look(clerk).await;
    assert_eq!(after["late"], 50_000, "{after}");
    after["late"] = json!(0);
    assert_eq!(after, before);
    // Qayta ochilsa, hammasi yangi stavkada qayta sanaladi.
    let open = format!("{own}/reopen");
    assert_eq!(
        ustoz.send("POST", &open, json!({"month": last})).await.0,
        NO
    );
    assert_eq!(
        clerk.send("POST", &open, json!({"month": last})).await.0,
        OK
    );
    assert_eq!(
        clerk.send("POST", &open, json!({"month": last})).await.0,
        MISSING
    );
    let now = look(clerk).await;
    assert_eq!(
        (&now["closed"], &now["lessons"], &now["amount"]),
        (&json!(false), &json!(2), &json!(180_000)),
        "{now}"
    );
    // Qat'iy maosh ishga kirmasidan oldingi oyga yozilmaydi.
    let body = json!({"kind": "fixed", "value": 3_000_000});
    assert_eq!(owner.send("PUT", &rate, body).await.0, OK);
    let (_, w) = ustoz.get(&own).await;
    assert_eq!(
        (&w["months"][0]["amount"], &w["months"][1]["amount"]),
        (&json!(3_000_000), &json!(0)),
        "{w}"
    );
}

/// Yangi xodim ochib, parolini almashtirib kiradi.
async fn hire(
    apps: &[Router; 2],
    owner: &mut Browser,
    name: &str,
    phone: &str,
    can: Value,
    branch: &Value,
) -> Browser {
    let role = json!({"name": format!("{name} roli"), "note": "", "can": can});
    let (status, role) = owner.send("POST", "/api/roles", role).await;
    assert_eq!(status, OK, "{role}");
    let body = json!({"name": name, "phone": phone, "role_id": role, "branch_id": branch, "password": "vaqtincha-1"});
    assert_eq!(owner.send("POST", "/api/staff", body).await.0, OK);
    let mut b = Browser::new(&apps[1], "10.0.0.31");
    assert_eq!(b.login(phone, "vaqtincha-1").await, OK);
    let body = json!({"old": "vaqtincha-1", "new": PASSWORD});
    assert_eq!(b.send("POST", "/api/me/password", body).await.0, OK);
    b
}

/// Formalar: xodim tuzadi, kirmagan odam to'ldiradi, ariza Lidlarga tushadi.
async fn forms(apps: &[Router; 2], owner: &mut Browser, s: &Study) {
    let uri = "/api/forms";
    let mut guest = Browser::new(&apps[1], "10.0.7.1");
    let (_, lists) = owner.get("/api/lists").await;
    let item = |list: &str, name: &str| {
        let mut all = lists.as_array().unwrap().iter();
        let one = all.find(|x| x["list"] == list && x["name"] == name);
        one.unwrap()["id"].clone()
    };
    let q = |id: &str, kind: &str, std: Value, label: &str| json!({"id": id, "kind": kind, "std": std, "label": label, "hint": "", "place": "", "req": false, "opts": [], "other": false, "min": null, "max": null, "only": [], "when": null});
    let mut time = q("vaqt", "radio", Value::Null, "Qaysi vaqt");
    time["opts"] = json!([{"id": "a", "name": "Ertalab"}, {"id": "b", "name": "Kechqurun"}]);
    time["other"] = json!(true);
    let mut why = q("nega", "text", Value::Null, "Nega kechqurun");
    why["req"] = json!(true);
    why["when"] = json!({"id": "vaqt", "any": ["b"]});
    let ali = owner.get("/api/me").await.1["id"].clone();
    let def = json!({
        "title": "O'quv yili: qabul", "text": "", "slug": "", "button": "", "color": "", "logo": true, "on": true,
        "course_id": null, "branch_id": null,
        "qs": [q("ism", "text", json!("name"), "Ism"), q("tel", "phone", json!("phone"), "Telefon"), time, why,
               q("ota", "phone", json!("parent_phone"), "Ota-onangiz raqami"), q("pochta", "email", Value::Null, "Email")],
        "done": {"title": "", "text": "", "url": "", "channel": false},
        "rule": {"stage_id": null, "staff_id": ali, "mins": 30, "merge": true, "from": null, "till": null, "limit": null, "closed": ""},
    });

    // Ruxsatsiz ochilmaydi, xato forma saqlanmaydi.
    assert_eq!(guest.get(uri).await.0, StatusCode::UNAUTHORIZED);
    let mut clerk = hire(
        apps,
        owner,
        "Forma ko'rmas",
        "971119981",
        json!({"lidlar": 2}),
        &Value::Null,
    )
    .await;
    assert_eq!(clerk.get(uri).await.0, NO);
    assert_eq!(clerk.send("POST", uri, def.clone()).await.0, NO);
    let bad = |path: &str, v: Value| {
        let mut d = def.clone();
        *d.pointer_mut(path).unwrap() = v;
        d
    };
    let trial = item("stages", "Sinov darsida");
    for (path, v, want) in [
        ("/title", json!(" "), BAD),
        ("/slug", json!("Qabul 1"), BAD),
        ("/done/url", json!("javascript:alert(1)"), BAD),
        ("/rule/stage_id", trial, BAD),
        ("/rule/mins", json!(0), BAD),
        ("/qs/0/std", Value::Null, BAD),
        (
            "/qs/2/opts",
            json!([{"id": "a", "name": "Bitta"}]),
            CONFLICT,
        ),
        ("/qs/3/when/any", json!(["yoq"]), CONFLICT),
        ("/qs/2/when", json!({"id": "nega", "any": ["a"]}), CONFLICT),
        ("/qs/1/id", json!("ism"), CONFLICT),
    ] {
        let (status, got) = owner.send("POST", uri, bad(path, v)).await;
        assert_eq!(status, want, "{path}: {got}");
    }
    let (status, id) = owner.send("POST", uri, def.clone()).await;
    assert_eq!(status, OK, "{id}");
    // Shu nomli ikkinchisiga boshqa manzil beriladi.
    let two = owner.send("POST", uri, def.clone()).await.1;
    let row = async |b: &mut Browser, id: &Value| {
        let (_, all) = b.get(uri).await;
        let mut all = all["forms"].as_array().unwrap().iter();
        all.find(|f| f["id"] == *id).unwrap().clone()
    };
    assert_eq!(row(owner, &id).await["def"]["slug"], "oquv-yili-qabul");
    assert_eq!(row(owner, &two).await["def"]["slug"], "oquv-yili-qabul-2");

    // Begona odam faqat savollarni ko'radi: qoida va mas'ul chiqmaydi.
    let (status, open) = guest.get("/api/open/forms/oquv-yili-qabul").await;
    assert_eq!(status, OK, "{open}");
    assert_eq!(open["qs"].as_array().unwrap().len(), 6);
    assert_eq!(
        (&open["rule"], &open["closed"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(guest.get("/api/open/forms/yoq").await.0, MISSING);

    let send = "/api/open/forms";
    let fill = |name: &str, phone: &str, more: Value| {
        let mut all = vec![
            json!({"id": "ism", "values": [name]}),
            json!({"id": "tel", "values": [phone]}),
        ];
        all.extend(more.as_array().unwrap().iter().cloned());
        json!({"slug": "oquv-yili-qabul", "source": item("sources", "Instagram"), "ad": "qish", "replies": all})
    };
    let one = |id: &str, v: &str| json!([{"id": id, "values": [v]}]);
    for more in [
        one("vaqt", "yoq"),
        one("vaqt", "b"),
        one("pochta", "noto'g'ri"),
        one("ota", "12"),
        json!([{"id": "vaqt", "values": ["a"], "other": "yana"}]),
    ] {
        let (status, got) = guest
            .send("POST", send, fill("Lola", "983330001", more.clone()))
            .await;
        assert_eq!(status, CONFLICT, "{more}: {got}");
    }
    let (status, _) = guest
        .send("POST", send, fill("", "983330001", json!([])))
        .await;
    assert_eq!(status, CONFLICT);
    // Boshqa saytdan yuborilmaydi.
    let body = fill("Lola", "983330001", json!([]));
    assert_eq!(
        guest.send_from("cross-site", "POST", send, body).await.0,
        NO
    );
    // Ko'rinmagan savolning javobi olinmaydi.
    let more = json!([{"id": "vaqt", "values": ["a"]}, {"id": "nega", "values": ["yashirin"]}, {"id": "pochta", "values": ["lola@example.com"]}]);
    let (status, got) = guest
        .send("POST", send, fill("Lola", "983330001", more))
        .await;
    assert_eq!(status, OK, "{got}");
    let mine = format!("/api/leads?form={id}");
    let (_, page) = owner.get(&mine).await;
    assert_eq!(page["rows"].as_array().unwrap().len(), 1, "{page}");
    let lead = &page["rows"][0];
    assert_eq!(
        (&lead["name"], &lead["phone"]),
        (&json!("Lola"), &json!("983330001"))
    );
    assert_eq!(lead["source_id"], item("sources", "Instagram"));
    assert_eq!(lead["staff_id"], ali);
    assert_eq!(lead["todos"][0]["text"], "Arizaga qo'ng'iroq qiling: Lola");
    let card = format!("/api/leads/{}", lead["id"]);
    let (_, got) = owner.get(&card).await;
    let told = got["forms"][0]["answers"].to_string();
    assert!(
        told.contains("Ertalab") && !told.contains("yashirin"),
        "{told}"
    );
    assert_eq!(got["forms"][0]["ad"], "qish");
    // Raqamni ko'rmaydigan xodimga formadagi raqam va email ham chiqmaydi.
    let told = clerk.get(&card).await.1["forms"][0]["answers"].to_string();
    assert!(told.contains("Ertalab"), "{told}");
    assert!(
        !told.contains("983330001") && !told.contains("lola@"),
        "{told}"
    );

    // Shu raqamdan yana: bitta lid, bori almashmaydi, bo'shi to'ladi.
    let more = json!([{"id": "vaqt", "values": ["b"]}, {"id": "nega", "values": ["Maktab"]}, {"id": "ota", "values": ["983330002"]}]);
    assert_eq!(
        guest
            .send("POST", send, fill("Lolaxon", "983330001", more))
            .await
            .0,
        OK
    );
    let (_, page) = owner.get(&mine).await;
    assert_eq!(page["rows"].as_array().unwrap().len(), 1, "{page}");
    let lead = &page["rows"][0];
    assert_eq!(
        (&lead["name"], &lead["parent_phone"]),
        (&json!("Lola"), &json!("983330002"))
    );
    let (_, got) = owner.get(&card).await;
    assert_eq!(got["forms"].as_array().unwrap().len(), 2);
    let text = got["events"][0]["text"].as_str().unwrap();
    assert!(
        text.contains("Lolaxon") && !text.contains("98333"),
        "{text}"
    );
    let (_, log) = owner.get("/api/audit?q=Lola").await;
    assert!(
        !log.to_string().contains("983330001"),
        "raqam tarixga tushmasin"
    );

    // Chegara to'lsa, muddati o'tsa yoki o'chirilsa, ariza olinmaydi.
    let put = format!("{uri}/{id}");
    let mut full = def.clone();
    full["slug"] = json!("oquv-yili-qabul");
    let today = crm::timetable::today();
    for (path, v, why) in [
        ("/rule/limit", json!(2), "2 ta ariza to'ldi"),
        ("/rule/till", json!(today - Days::new(1)), "Muddati tugagan"),
        ("/rule/from", json!(today + Days::new(1)), "dan ochiladi"),
        ("/on", json!(false), "O'chirilgan"),
    ] {
        let mut d = full.clone();
        *d.pointer_mut(path).unwrap() = v;
        let (status, got) = owner.send("PUT", &put, d).await;
        assert_eq!(status, OK, "{got}");
        let f = row(owner, &id).await;
        assert!(f["shut"].as_str().unwrap().contains(why), "{f}");
        let (_, open) = guest.get("/api/open/forms/oquv-yili-qabul").await;
        assert_eq!(
            (&open["closed"], &open["qs"]),
            (&json!("Qabul yakunlandi"), &json!([]))
        );
        let (status, _) = guest
            .send("POST", send, fill("Kech", "983330009", json!([])))
            .await;
        assert_eq!(status, CONFLICT, "{path}");
    }
    let mut d = full.clone();
    d["slug"] = json!("oquv-yili-qabul-2");
    assert_eq!(owner.send("PUT", &put, d).await.0, CONFLICT, "manzil band");

    // Savol formadan olinsa ham, kelgan arizadagi javobi turadi.
    let mut d = full.clone();
    let qs = d["qs"].as_array_mut().unwrap();
    qs.retain(|q| q["id"] != "vaqt" && q["id"] != "nega");
    assert_eq!(owner.send("PUT", &put, d).await.0, OK);
    let told = owner.get(&card).await.1["forms"].to_string();
    assert!(
        told.contains("Qaysi vaqt") && told.contains("Ertalab") && told.contains("Kechqurun"),
        "{told}"
    );

    // Kurs belgilab qo'yilsa so'ralmaydi, unga bog'liq savol shunga qarab chiqadi.
    let (_, courses) = owner.get("/api/courses").await;
    let live = courses
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["archived"] == false)
        .unwrap();
    let mut d = full.clone();
    d["qs"]
        .as_array_mut()
        .unwrap()
        .push(q("kurs", "select", json!("course"), "Kurs"));
    let mut tie = q("daraja", "text", Value::Null, "Daraja");
    tie["when"] = json!({"id": "kurs", "any": [live["id"].to_string()]});
    d["qs"].as_array_mut().unwrap().push(tie);
    assert_eq!(owner.send("PUT", &put, d.clone()).await.0, OK);
    let see = async |b: &mut Browser| {
        let (_, open) = b.get("/api/open/forms/oquv-yili-qabul").await;
        let all = open["qs"].as_array().unwrap().iter();
        all.map(|q| q["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(see(&mut guest).await[6..], ["kurs", "daraja"]);
    d["course_id"] = live["id"].clone();
    assert_eq!(owner.send("PUT", &put, d).await.0, OK);
    assert_eq!(see(&mut guest).await[6..], ["daraja"]);

    // Filial xodimi faqat o'z filialining formasini ko'radi.
    let can = json!({"marketing": 2, "arxiv": 2});
    let mut far = hire(apps, owner, "Filial marketing", "971119982", can, &s.here).await;
    assert_eq!(far.get(uri).await.1["forms"], json!([]));
    assert_eq!(far.send("PUT", &put, full.clone()).await.0, MISSING);
    let mut d = full.clone();
    (d["slug"], d["rule"]["staff_id"]) = (json!("filial"), Value::Null);
    let (status, own) = far.send("POST", uri, d).await;
    assert_eq!(status, OK, "{own}");
    assert_eq!(row(&mut far, &own).await["def"]["branch_id"], s.here);

    // Javoblar tahlili: lidlarni ko'rmaydigan marketolog ism va raqamlarni ham ko'rmaydi.
    let answers = format!("{put}/answers");
    let (status, got) = owner.get(&answers).await;
    assert_eq!(status, OK, "{got}");
    let all = got.as_array().unwrap();
    assert!(
        all.iter()
            .any(|x| x["ad"] == "qish" && x["answers"].to_string().contains("Ertalab")),
        "{got}"
    );
    assert_eq!(
        (clerk.get(&answers).await.0, far.get(&answers).await.0),
        (NO, NO)
    );
    let can = json!({"marketing": 2, "lidlar": 1});
    let mut blind = hire(
        apps,
        owner,
        "Raqamsiz marketing",
        "971119983",
        can,
        &Value::Null,
    )
    .await;
    let (status, got) = blind.get(&answers).await;
    assert_eq!(status, OK, "{got}");
    assert!(
        got.to_string().contains("Ertalab") && !got.to_string().contains("983330001"),
        "{got}"
    );

    // Manba va reklama bo'yicha: bitta lid ikki marta yozilsa ham reklamada bitta.
    let (_, stats) = owner.get("/api/leads/stats").await;
    let sum: u64 = stats["sources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["leads"].as_u64().unwrap())
        .sum();
    assert_eq!(json!(sum), stats["total"], "{stats}");
    let mut ads = stats["ads"].as_array().unwrap().iter();
    let winter = ads.find(|x| x["ad"] == "qish").unwrap()["leads"]
        .as_u64()
        .unwrap();
    let mut people: Vec<_> = all
        .iter()
        .filter(|x| x["ad"] == "qish")
        .map(|x| x["lead_id"].as_i64())
        .collect();
    people.sort();
    people.dedup();
    assert!(winter >= 1 && winter <= people.len() as u64, "{stats}");

    let shut = format!("{put}/archive");
    assert_eq!(
        owner.send("POST", &shut, json!({"archived": true})).await.0,
        OK
    );
    assert_eq!(
        guest.get("/api/open/forms/oquv-yili-qabul").await.0,
        MISSING
    );
    assert_eq!(owner.send("PUT", &put, full).await.0, CONFLICT);
}

/// hopeschool.uz dan imzo bilan kelgan arizalar.
async fn site(apps: &[Router; 2], owner: &mut Browser) {
    use hmac::{Hmac, KeyInit, Mac};
    let post = async |app: &Router, key: &str, late: i64, body: &str| {
        let at = (chrono::Utc::now().timestamp() - late).to_string();
        let mac = Hmac::<sha2::Sha256>::new_from_slice(key.as_bytes()).unwrap();
        let sum = mac.chain_update(format!("{at}.{body}")).finalize();
        let sum: String = sum
            .into_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let req = Request::builder()
            .method("POST")
            .uri("/api/open/site")
            .header("x-imzo", format!("{at}.{sum}"))
            .body(Body::from(body.to_owned()))
            .unwrap();
        app.clone().oneshot(req).await.unwrap().status()
    };
    let (_, courses) = owner.get("/api/courses").await;
    let mut courses = courses.as_array().unwrap().iter();
    let course = courses.find(|c| c["archived"] == false).unwrap();
    let ask = |id: i64, more: Value| {
        let mut b = json!({"id": format!("{id}-1766650000"), "name": "Saytdan kelgan", "phone": "+998984440001", "note": "Kechqurun bo'lsin", "source": "telegram", "source_name": "Telegram", "at": 1_781_000_000});
        b.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        b.to_string()
    };
    let one = ask(
        1,
        json!({"course": course["name"].as_str().unwrap().to_uppercase(), "ad": "qish"}),
    );
    assert_eq!(post(&apps[0], "boshqa-kalit", 0, &one).await, NO);
    assert_eq!(post(&apps[0], SITE_KEY, 600, &one).await, NO, "eskirgan");
    let guest = Browser::new(&apps[0], "10.0.7.9");
    let bare = guest
        .raw("POST", "/api/open/site", one.clone().into())
        .await;
    assert_eq!(bare.0, NO, "imzosiz");
    let bad = ask(9, json!({"phone": "12"}));
    assert_eq!(post(&apps[0], SITE_KEY, 0, &bad).await, BAD);
    let bad = ask(9, json!({"at": 0}));
    assert_eq!(post(&apps[0], SITE_KEY, 0, &bad).await, BAD);
    let bad = ask(9, json!({"id": ""}));
    assert_eq!(post(&apps[0], SITE_KEY, 0, &bad).await, BAD);

    // Ikki nusxaga birdan kelsa ham bitta.
    let both = tokio::join!(
        post(&apps[0], SITE_KEY, 0, &one),
        post(&apps[1], SITE_KEY, 0, &one)
    );
    assert_eq!(both, (OK, OK));
    let find = "/api/leads?q=984440001";
    let (_, page) = owner.get(find).await;
    assert_eq!(page["rows"].as_array().unwrap().len(), 1, "{page}");
    let lead = page["rows"][0].clone();
    assert_eq!(lead["course_id"], course["id"]);
    let card = format!("/api/leads/{}", lead["id"]);
    let (_, got) = owner.get(&card).await;
    let events = got["events"].as_array().unwrap();
    assert_eq!(events.len(), 1, "{got}");
    // Kechikib kelgan ariza ham asl sanasi bilan turadi.
    assert!(
        events[0]["at"].as_str().unwrap().starts_with("2026-06-09"),
        "{got}"
    );
    let text = events[0]["text"].as_str().unwrap();
    assert!(
        text.contains("hopeschool.uz") && text.contains("Reklama: qish"),
        "{text}"
    );

    // Sayt kurs va aloqa ma'lumotini oladi: imzosiz berilmaydi, ichki izoh chiqmaydi.
    let info = async |app: &Router, key: &str| {
        let at = chrono::Utc::now().timestamp().to_string();
        let mac = Hmac::<sha2::Sha256>::new_from_slice(key.as_bytes()).unwrap();
        let sum = mac.chain_update(format!("{at}.")).finalize().into_bytes();
        let sum: String = sum.iter().map(|b| format!("{b:02x}")).collect();
        let req = Request::builder()
            .uri("/api/open/site")
            .header("x-imzo", format!("{at}.{sum}"))
            .body(Body::empty())
            .unwrap();
        let res = app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let body = axum::body::to_bytes(res.into_body(), 1 << 20).await;
        let body = body.unwrap();
        (status, serde_json::from_slice::<Value>(&body).unwrap())
    };
    assert_eq!(info(&apps[0], "boshqa-kalit").await.0, NO);
    let bare = guest.raw("GET", "/api/open/site", vec![]).await;
    assert_eq!(bare.0, NO, "imzosiz");
    let new = json!({"name": "Saytdagi kurs", "note": "ichki gap", "price": 310_000});
    let (_, id) = owner.send("POST", "/api/courses", new).await;
    let shown = async |app: &Router| {
        let (status, got) = info(app, SITE_KEY).await;
        assert_eq!(status, OK);
        assert!(!got.to_string().contains("ichki gap"), "{got}");
        let all = got["courses"].as_array().unwrap().clone();
        all.into_iter().find(|c| c["id"] == id).unwrap()
    };
    let want = json!({"id": id, "name": "Saytdagi kurs", "price": 310_000, "shown": true});
    assert_eq!(shown(&apps[1]).await, want);
    let uri = format!("/api/courses/{id}");
    let hide = json!({"name": "Saytdagi kurs", "note": "", "price": 310_000, "on_site": false});
    assert_eq!(owner.send("PUT", &uri, hide.clone()).await.0, OK);
    assert_eq!(shown(&apps[0]).await["shown"], false);
    let mut show = hide;
    show["on_site"] = json!(true);
    assert_eq!(owner.send("PUT", &uri, show).await.0, OK);
    let shut = json!({"archived": true});
    let uri = format!("{uri}/archive");
    assert_eq!(owner.send("POST", &uri, shut).await.0, OK);
    assert_eq!(shown(&apps[0]).await["shown"], false, "arxivdagi kurs");

    // Boshqa ariza, shu raqam: bitta lid. Notanish kurs va manba yo'qolmaydi, bor izoh almashmaydi.
    let two = ask(
        2,
        json!({"name": "A".repeat(140), "course": "Astronomiya", "source": "radio", "source_name": "Radio", "note": "Ertalab"}),
    );
    assert_eq!(post(&apps[0], SITE_KEY, 0, &two).await, OK);
    let (_, page) = owner.get(find).await;
    assert_eq!(page["rows"].as_array().unwrap().len(), 1, "{page}");
    let (_, got) = owner.get(&card).await;
    let text = got["events"][0]["text"].as_str().unwrap();
    for part in ["Kursi: Astronomiya", "Manbasi: Radio", "Izohi: Ertalab"] {
        assert!(text.contains(part), "{text}");
    }
    // Guruhga ketadigan amallarda saytda yozgani bor, telefon raqami yo'q.
    let more = json!({"phone": "+998984440002", "course": "Astronomiya", "ad": "bahor"});
    assert_eq!(post(&apps[0], SITE_KEY, 0, &ask(3, more)).await, OK);
    let more =
        json!({"phone": "+998984440003", "course": "Raqamim 98 444 00 03", "ad": "984440003"});
    assert_eq!(post(&apps[0], SITE_KEY, 0, &ask(4, more)).await, OK);
    let (_, log) = owner.get("/api/audit?q=Saytdan%20kelgan").await;
    let log = log.to_string();
    for part in ["Kursi: Astronomiya", "Reklama: qish", "Reklama: bahor"] {
        assert!(log.contains(part), "{part}: {log}");
    }
    let digits: String = log.chars().filter(|c| !" +-".contains(*c)).collect();
    assert!(!digits.contains("984440003"), "{log}");
    // Lid yopilgandan keyin birinchisi qayta kelsa, yangisi ochilmaydi.
    let shut = json!({"archived": true});
    assert_eq!(
        owner.send("POST", &format!("{card}/archive"), shut).await.0,
        OK
    );
    assert_eq!(post(&apps[1], SITE_KEY, 0, &one).await, OK);
    let (_, page) = owner.get(find).await;
    assert_eq!(page["rows"], json!([]));
}

/// Lidlar: ariza, izoh, bosqich, sinov, qabul va rad. Qabul xodimi rolida ishlaydi.
async fn leads(db: &DatabaseConnection, apps: &[Router; 2], owner: &mut Browser, s: &Study) {
    let uri = "/api/leads";
    let can = json!({"lidlar": 2, "davomat": 1, "oquvchilar": 2, "guruhlar": 1, "telefon": 2});
    let none = json!({"davomat": 2, "oquvchilar": 2});
    let mut other = hire(apps, owner, "Lidsiz", "971119997", none, &Value::Null).await;
    assert_eq!(other.get(uri).await.0, NO);
    let mut clerk = hire(apps, owner, "Qabulchi", "971119998", can, &Value::Null).await;

    let (_, lists) = owner.get("/api/lists").await;
    let item = |list: &str, name: &str| {
        let mut all = lists.as_array().unwrap().iter();
        let row = all.find(|x| x["list"] == list && (x["key"] == name || x["name"] == name));
        row.unwrap_or_else(|| panic!("{list} {name}: {lists}"))["id"].clone()
    };
    // Nomlari oldingi testda o'zgargan bo'lishi mumkin, shuning uchun birinchisi olinadi.
    let first = |list: &str| {
        let mut all = lists.as_array().unwrap().iter();
        all.find(|x| x["list"] == list && x["archived"] == false)
            .unwrap()["id"]
            .clone()
    };
    let (new, trial) = (item("stages", "new"), item("stages", "trial"));
    let (done, lost) = (item("stages", "student"), item("stages", "rejected"));
    let mut stages = lists.as_array().unwrap().iter();
    let talk =
        stages.find(|x| x["list"] == "stages" && x["key"].is_null() && x["archived"] == false);
    let talk = talk.unwrap()["id"].clone();
    let (source, tag, call) = (first("sources"), first("tags"), first("calls"));
    let why = first("rejects");
    let form = |name: &str, phone: &str, branch: &Value| {
        json!({"name": name, "phone": phone, "parent_name": "", "parent_phone": "", "course_id": null,
        "branch_id": branch, "source_id": source, "staff_id": null, "tags": [], "note": ""})
    };

    // Qo'shish va tekshiruvlar
    let mut bad = form("Lid Bir", "981110001", &s.here);
    bad["source_id"] = talk.clone();
    assert_eq!(clerk.send("POST", uri, bad).await.0, BAD);
    let no_phone = form("Lid Bir", "", &s.here);
    assert_eq!(clerk.send("POST", uri, no_phone).await.0, BAD);
    let (status, id) = clerk
        .send("POST", uri, form("Lid Bir", "981110001", &s.here))
        .await;
    assert_eq!(status, OK, "{id}");
    let far = clerk
        .send("POST", uri, form("Lid Olis", "981110002", &s.there))
        .await
        .1;
    let (_, same) = clerk
        .send("POST", "/api/leads/lookup", json!({"phone": "981110001"}))
        .await;
    assert_eq!(same[0]["name"], "Lid Bir");
    let one = format!("{uri}/{id}");

    // Tahrir: teg, mas'ul va raqam. Raqamning o'zi tarixda ko'rinmaydi.
    let (_, page) = clerk.get(uri).await;
    let kamola = page["people"].as_array().unwrap();
    let kamola = kamola.iter().find(|p| p["name"] == "Qabulchi").unwrap()["id"].clone();
    assert!(!page.to_string().contains("\"Ali\""), "{page}");
    let mut edit = form("Lid Bir", "981110009", &s.here);
    edit["tags"] = json!([tag]);
    edit["staff_id"] = kamola.clone();
    let (status, got) = clerk.send("PUT", &one, edit.clone()).await;
    assert_eq!(status, OK, "{got}");
    edit["staff_id"] = s.ali.clone();
    assert_eq!(clerk.send("PUT", &one, edit).await.0, BAD);

    // Filtrlar
    let names = async |b: &mut Browser, query: &str| {
        let (status, page) = b.get(&format!("{uri}?{query}")).await;
        assert_eq!(status, OK, "{page}");
        let rows = page["rows"].as_array().unwrap().iter();
        rows.map(|r| r["name"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let both = ["Lid Olis", "Lid Bir"];
    assert_eq!(names(&mut clerk, "board=true").await, both);
    assert_eq!(names(&mut clerk, &format!("tag={tag}")).await, ["Lid Bir"]);
    assert_eq!(names(&mut clerk, "staff=0").await, ["Lid Olis"]);
    assert_eq!(names(&mut clerk, "q=98%20111%2000%2009").await, ["Lid Bir"]);
    assert_eq!(names(&mut clerk, "q=lid%20bir").await, ["Lid Bir"]);
    assert_eq!(names(&mut clerk, "state=vazifasiz").await, both);
    assert!(names(&mut clerk, "state=turib").await.is_empty());
    let sql = format!("UPDATE lead SET stage_at = '2026-01-01 00:00:00+00:00' WHERE id = {far}");
    db.execute_unprepared(&sql).await.unwrap();
    assert_eq!(names(&mut clerk, "state=turib").await, ["Lid Olis"]);
    assert!(names(&mut clerk, &format!("stage={talk}")).await.is_empty());

    // Qo'ng'iroq va keyingi qadam: eslatma lidga bog'lanadi va tahrirda uzilmaydi.
    let notes = format!("{one}/notes");
    let day = crm::timetable::today() + Days::new(1);
    let empty = json!({"text": " ", "result_id": null, "next": null});
    assert_eq!(clerk.send("POST", &notes, empty).await.0, BAD);
    let body = json!({"text": "", "result_id": call, "next": {"day": day, "time": "10:00"}});
    let (status, got) = clerk.send("POST", &notes, body).await;
    assert_eq!(status, OK, "{got}");
    let (_, card) = clerk.get(&one).await;
    let todo = card["lead"]["todos"][0].clone();
    assert_eq!(
        (&todo["time"], &todo["mine"]),
        (&json!("10:00"), &json!(true))
    );
    assert_eq!(names(&mut clerk, "state=vazifasiz").await, ["Lid Olis"]);
    let body =
        json!({"text": "Ertaga", "day": day, "time": "11:00", "repeat": "bir", "staff_id": null});
    let own = format!("/api/todos/{}", todo["id"]);
    assert_eq!(clerk.send("PUT", &own, body).await.0, OK);
    let (_, card) = clerk.get(&one).await;
    assert_eq!(card["lead"]["todos"][0]["time"], "11:00");

    // Bosqich: sinov va qabul guruhsiz bo'lmaydi, rad sababsiz bo'lmaydi.
    let stage = format!("{one}/stage");
    let to = |id: &Value, why: &Value| json!({"stage_id": id, "reject_id": why});
    let none = Value::Null;
    assert_eq!(clerk.send("POST", &stage, to(&talk, &none)).await.0, OK);
    assert_eq!(clerk.send("POST", &stage, to(&trial, &none)).await.0, BAD);
    assert_eq!(clerk.send("POST", &stage, to(&lost, &none)).await.0, BAD);

    // Sinov, rad (guruhdan ham chiqadi), yana sinov, o'quvchi sahifasidan qabul.
    let back = format!("/api/staff/{}/archive", s.ali);
    let body = json!({"archived": false});
    assert_eq!(owner.send("POST", &back, body).await.0, OK);
    let body = s.group("Lid guruhi", &s.ali, "06:00", "06:50", &s.rooms[0]);
    let (status, g) = owner.send("POST", "/api/groups", body).await;
    assert_eq!(status, OK, "{g}");
    let extra = s.group("Lid guruhi 2", &s.ali, "07:00", "07:50", &s.rooms[0]);
    let (status, second) = owner.send("POST", "/api/groups", extra).await;
    assert_eq!(status, OK, "{second}");
    let join = format!("{one}/join");
    let try_it = json!({"group_id": g, "trial": true, "parents": true});
    let (status, kid) = clerk.send("POST", &join, try_it.clone()).await;
    assert_eq!(status, OK, "{kid}");
    assert_eq!(
        clerk.send("POST", &stage, to(&talk, &none)).await.0,
        CONFLICT
    );
    let (_, student) = owner.get(&format!("/api/students/{kid}")).await;
    let phones = (&student["phone"], &student["parent_phone"]);
    assert_eq!(phones, (&Value::Null, &json!("981110009")), "{student}");
    // Shu bola boshqa guruhda haqiqiy o'qiyapti: rad etish unga tegmaydi.
    let enrolls = format!("/api/students/{kid}/enrolls");
    let body = json!({"group_id": second, "trial": false});
    assert_eq!(owner.send("POST", &enrolls, body).await.0, OK);
    assert_eq!(clerk.send("POST", &stage, to(&lost, &why)).await.0, OK);
    let (_, card) = clerk.get(&one).await;
    assert_eq!(card["lead"]["reject_id"], why);
    assert_eq!(
        card["lead"]["todos"],
        json!([]),
        "yopilgan lid eslatilmaydi"
    );
    assert_eq!(
        card["groups"],
        json!([{"group_id": second, "trial": false}])
    );
    let (status, again) = clerk.send("POST", &join, try_it).await;
    assert_eq!(
        (status, &again),
        (OK, &kid),
        "o'quvchi ikkinchi marta ochilmaydi"
    );
    let (_, student) = owner.get(&format!("/api/students/{kid}")).await;
    let open = student["enrolls"].as_array().unwrap().iter();
    let mut open = open.filter(|e| e["group_id"] == g && e["to"].is_null());
    let enroll = open.next().unwrap()["id"].clone();
    // Sinov o'quvchi sahifasidan to'xtatildi: rad etilgani emas, «Yangi» bo'ladi. Qaytsa, yana sinov.
    let stop = format!("/api/enrolls/{enroll}/leave");
    let finish = async |owner: &mut Browser, who: &Value, on: bool| {
        let (_, kid) = owner.get(&format!("/api/students/{who}")).await;
        for e in kid["enrolls"].as_array().unwrap() {
            if e["trial"] == false && e["to"].is_null() == on {
                let uri = format!("/api/enrolls/{}/leave", e["id"]);
                assert_eq!(owner.send("POST", &uri, json!({"left": on})).await.0, OK);
            }
        }
    };
    finish(owner, &kid, true).await;
    for (left, stage) in [(true, &new), (false, &trial)] {
        let (status, got) = owner.send("POST", &stop, json!({"left": left})).await;
        assert_eq!(status, OK, "{got}");
        let (_, card) = clerk.get(&one).await;
        assert_eq!(&card["lead"]["stage_id"], stage, "{card}");
    }
    finish(owner, &kid, false).await;
    let accept = format!("/api/enrolls/{enroll}/accept");
    assert_eq!(owner.send("POST", &accept, json!({})).await.0, OK);
    let (_, card) = clerk.get(&one).await;
    assert_eq!(card["lead"]["stage_id"], done, "{card}");
    assert!(card["lead"]["reject_id"].is_null());
    assert_eq!(
        clerk.send("POST", &stage, to(&new, &none)).await.0,
        CONFLICT
    );
    let steps = card["events"].as_array().unwrap().iter().rev();
    let steps = steps.filter(|e| e["kind"] == "bosqich");
    let steps: Vec<_> = steps.map(|e| e["to_stage"].clone()).collect();
    assert_eq!(
        steps,
        [&talk, &trial, &lost, &trial, &new, &trial, &done].map(Value::clone)
    );

    // Tahlil: rad etilib qaytgani ham yetgan bosqichida sanaladi.
    let (status, stats) = clerk.get("/api/leads/stats").await;
    assert_eq!((status, &stats["total"]), (OK, &json!(2)), "{stats}");
    let reached = |id: &Value| {
        let mut all = stats["stages"].as_array().unwrap().iter();
        all.find(|x| &x["stage_id"] == id).unwrap()["reached"].clone()
    };
    assert_eq!(
        (reached(&new), reached(&trial), reached(&done)),
        (json!(2), json!(1), json!(1))
    );
    let mut team = stats["staff"].as_array().unwrap().iter();
    let mine = team.find(|x| x["staff_id"] == kamola).unwrap();
    assert_eq!(
        (&mine["leads"], &mine["won"], &mine["calls"], &mine["moves"]),
        (&json!(1), &json!(1), &json!(1), &json!(4)),
        "{stats}"
    );
    let day = crm::timetable::today();
    let past = format!("/api/leads/stats?to={}", day - Days::new(1));
    assert_eq!(clerk.get(&past).await.1["total"], 0);
    let now = format!("/api/leads/stats?from={day}&to={day}");
    assert_eq!(clerk.get(&now).await.1["total"], 2);
    assert_eq!(other.get("/api/leads/stats").await.0, NO);

    // Ko'piga birdan: o'quvchi bo'lgani bosqichida qoladi, teg va mas'ul hammasiga qo'yiladi.
    let many = "/api/leads/many";
    let set = |what: &str, to: &Value| json!({"ids": [id, far], "what": what, "to": to});
    assert_eq!(clerk.send("POST", many, set("bosqich", &lost)).await.0, BAD);
    assert_eq!(clerk.send("POST", many, set("masul", &s.ali)).await.0, BAD);
    let empty = json!({"ids": [], "what": "teg", "to": tag});
    assert_eq!(clerk.send("POST", many, empty).await.0, BAD);
    assert_eq!(other.send("POST", many, set("teg", &tag)).await.0, NO);
    let (_, got) = clerk.send("POST", many, set("bosqich", &talk)).await;
    assert_eq!(got, json!({"done": 1, "skipped": 1}));
    for what in ["teg", "masul"] {
        let to = if what == "teg" { &tag } else { &kamola };
        let (_, got) = clerk.send("POST", many, set(what, to)).await;
        assert_eq!(
            got,
            json!({"done": 1, "skipped": 0}),
            "biriga oldin qo'yilgan"
        );
    }
    let (_, card) = clerk.get(&format!("{uri}/{far}")).await;
    let l = &card["lead"];
    assert_eq!(
        (&l["stage_id"], &l["staff_id"], &l["tags"]),
        (&talk, &kamola, &json!([tag]))
    );
    let (_, trail) = owner.get("/api/audit").await;
    let log = format!("{}{trail}", card["events"]);
    assert!(log.contains("Telefoni o'zgardi"), "{log}");
    assert!(!log.contains("98111"), "{log}");

    // Sinovi to'xtagan bola keyin o'quvchi sahifasidan qabul qilinsa, lidi ham o'quvchi bo'ladi.
    let mut ids = vec![];
    for n in 1..=12 {
        let body = form(&format!("Kop {n:02}"), &format!("9811107{n:02}"), &s.here);
        ids.push(clerk.send("POST", uri, body).await.1);
    }
    let body = json!({"ids": ids, "what": "teg", "to": tag});
    assert_eq!(clerk.send("POST", many, body).await.1["done"], 12);
    let (_, trail) = owner.get("/api/audit").await;
    let last = trail["rows"][0]["changes"].to_string();
    assert!(last.contains("va yana 2 ta"), "{last}");
    let third = format!("{uri}/{}", ids[0]);
    let body = json!({"group_id": g, "trial": true});
    let (_, kid) = clerk.send("POST", &format!("{third}/join"), body).await;
    let page = format!("/api/students/{kid}");
    let enroll = owner.get(&page).await.1["enrolls"][0]["id"].clone();
    let stop = format!("/api/enrolls/{enroll}/leave");
    let left = json!({"left": true});
    assert_eq!(owner.send("POST", &stop, left).await.0, OK);
    assert_eq!(clerk.get(&third).await.1["lead"]["stage_id"], new);
    let body = json!({"group_id": second, "trial": false});
    let enrolls = format!("{page}/enrolls");
    assert_eq!(owner.send("POST", &enrolls, body).await.0, OK);
    assert_eq!(clerk.get(&third).await.1["lead"]["stage_id"], done);
    for x in &ids {
        let shut = format!("{uri}/{x}/archive");
        let body = json!({"archived": true});
        assert_eq!(owner.send("POST", &shut, body).await.0, OK);
    }

    // Izoh: yozgani va rahbar tahrirlaydi, oldingi matni qoladi, arxivlangani begonaga ko'rinmaydi.
    let olis = format!("{uri}/{far}");
    let body = json!({"text": "Birinchi", "result_id": null, "next": null});
    let write = format!("{olis}/notes");
    assert_eq!(clerk.send("POST", &write, body).await.0, OK);
    let note = clerk.get(&olis).await.1["events"][0].clone();
    assert_eq!(note["mine"], true, "{note}");
    let edit = format!("{uri}/events/{}", note["id"]);
    let set_text = |t: &str| json!({"text": t, "pinned": true});
    assert_eq!(clerk.send("PUT", &edit, set_text(" ")).await.0, BAD);
    for _ in 0..2 {
        // Ikkinchisida hech narsa o'zgarmaydi: xato ham, ortiqcha yozuv ham yo'q.
        assert_eq!(clerk.send("PUT", &edit, set_text("Ikkinchi")).await.0, OK);
    }
    let can = json!({"lidlar": 2, "arxiv": 2});
    let mut peer = hire(apps, owner, "Hamkasb", "971119996", can, &Value::Null).await;
    assert_eq!(peer.send("PUT", &edit, set_text("begona")).await.0, NO);
    let note = peer.get(&olis).await.1["events"][0].clone();
    assert_eq!(
        (&note["text"], &note["was"], &note["pinned"], &note["mine"]),
        (
            &json!("Ikkinchi"),
            &json!(["Birinchi"]),
            &json!(true),
            &json!(false)
        )
    );
    let hide = json!({"archived": true});
    assert_eq!(owner.send("PUT", &edit, hide).await.0, OK);
    let gone = peer.get(&olis).await.1["events"][0].clone();
    assert_eq!(
        (
            &gone["text"],
            &gone["was"],
            &gone["archived"],
            &gone["pinned"]
        ),
        (&json!(""), &json!([]), &json!(true), &json!(false))
    );
    assert_eq!(clerk.get(&olis).await.1["events"][0]["text"], "Ikkinchi");
    // Bosqich yozuvini hech kim o'zgartirmaydi.
    let (_, card) = owner.get(&olis).await;
    let mut steps = card["events"].as_array().unwrap().iter();
    let step = steps.find(|e| e["kind"] == "bosqich").unwrap();
    let step = format!("{uri}/events/{}", step["id"]);
    assert_eq!(owner.send("PUT", &step, set_text("x")).await.0, NO);

    // Birlashtirish: raqami bir xil bo'lishi shart, tarixi va vazifasi asosiysiga o'tadi.
    let mut pair = vec![];
    for (name, phone) in [
        ("Egiz Bir", "981112001"),
        ("Egiz Ikki", "981112001"),
        ("Boshqa", "981112002"),
    ] {
        pair.push(
            clerk
                .send("POST", uri, form(name, phone, &Value::Null))
                .await
                .1,
        );
    }
    let day = crm::timetable::today() + Days::new(1);
    let body =
        json!({"text": "Egizniki", "result_id": call, "next": {"day": day, "time": "10:00"}});
    let write = format!("{uri}/{}/notes", pair[1]);
    assert_eq!(clerk.send("POST", &write, body).await.0, OK);
    let merge = format!("{uri}/{}/merge", pair[0]);
    let from = |id: &Value| json!({"from": id});
    assert_eq!(
        clerk.send("POST", &merge, from(&pair[1])).await.0,
        NO,
        "arxiv ruxsati kerak"
    );
    assert_eq!(peer.send("POST", &merge, from(&pair[2])).await.0, CONFLICT);
    assert_eq!(peer.send("POST", &merge, from(&pair[0])).await.0, CONFLICT);
    // Yopilgan lidga ochig'i qo'shilmaydi.
    let stage = format!("{uri}/{}/stage", pair[0]);
    let body = to(&lost, &why);
    assert_eq!(clerk.send("POST", &stage, body).await.0, OK);
    let (status, _) = peer.send("POST", &merge, from(&pair[1])).await;
    assert_eq!(status, CONFLICT);
    let body = to(&new, &none);
    assert_eq!(clerk.send("POST", &stage, body).await.0, OK);
    let (status, got) = peer.send("POST", &merge, from(&pair[1])).await;
    assert_eq!(status, OK, "{got}");
    let (_, card) = clerk.get(&format!("{uri}/{}", pair[0])).await;
    let mut seen = card["events"].as_array().unwrap().iter();
    let moved = seen.find(|e| e["text"] == "Egizniki").unwrap();
    assert_eq!(moved["other"], "Egiz Ikki");
    assert_eq!(card["lead"]["todos"].as_array().unwrap().len(), 1);
    assert_eq!(card["twins"], json!([]));
    let shut = format!("{uri}/{}/archive", pair[1]);
    let body = json!({"archived": false});
    assert_eq!(peer.send("POST", &shut, body).await.0, OK);
    let (_, card) = clerk.get(&format!("{uri}/{}", pair[0])).await;
    assert!(!card["events"].to_string().contains("Egizniki"), "{card}");

    // Uchinchi darsga kelgach mas'ulga bitta eslatma tushadi, belgi qayta bosilsa ham bitta.
    let join = format!("{uri}/{}/join", pair[2]);
    let body = json!({"group_id": g, "trial": true});
    let (status, kid) = clerk.send("POST", &join, body).await;
    assert_eq!(status, OK, "{kid}");
    let (_, student) = owner.get(&format!("/api/students/{kid}")).await;
    let enroll = student["enrolls"][0]["id"].clone();
    let marks = format!("/api/groups/{g}/marks");
    let today = crm::timetable::today();
    let came =
        |x: &str| json!({"day": today, "items": [{"enroll_id": enroll, "came": x, "reason": ""}]});
    let tasks = async |b: &mut Browser| {
        let (_, card) = b.get(&format!("{uri}/{}", pair[2])).await;
        card["lead"]["todos"].as_array().unwrap().clone()
    };
    // Guruhda bugun ham dars bo'lsin: test hafta kuniga bog'lanib qolmaydi.
    let sql = format!("UPDATE group_plan SET days = '1234567' WHERE group_id = {g}");
    db.execute_unprepared(&sql).await.unwrap();
    let (status, got) = owner.send("PUT", &marks, came("keldi")).await;
    assert_eq!(status, OK, "{got}");
    assert!(tasks(&mut clerk).await.is_empty());
    for n in 1..=2 {
        let day = today - Days::new(n);
        let sql = format!(
            "INSERT INTO lesson (group_id, day, start, \"end\", room_id, teacher_id, homework) SELECT group_id, '{day}', start, \"end\", room_id, teacher_id, '' FROM lesson WHERE group_id = {g} AND day = '{today}'"
        );
        db.execute_unprepared(&sql).await.unwrap();
        let sql = format!(
            "INSERT INTO mark (lesson_id, enroll_id, day, came, reason, remark, who, at) SELECT l.id, {enroll}, l.day, 'keldi', '', '', 'x', '2026-01-01 00:00:00+00:00' FROM lesson l WHERE l.group_id = {g} AND l.day = '{day}'"
        );
        db.execute_unprepared(&sql).await.unwrap();
    }
    for x in ["kechikdi", "keldi"] {
        assert_eq!(owner.send("PUT", &marks, came(x)).await.0, OK);
        let own = tasks(&mut clerk).await;
        assert_eq!(own.len(), 1, "{own:?}");
        assert_eq!(
            own[0]["text"],
            "Sinov darslari tugadi: Boshqa. Qabul qilasizmi?"
        );
        assert_eq!(
            (&own[0]["who"], &own[0]["mine"]),
            (&json!("Qabulchi"), &json!(true))
        );
    }
    // Onasi o'z ismi bilan yozgan: bor o'quvchi tanlanadi, begona raqamdagisi tanlanmaydi.
    let body = form("Onasi", "981112002", &Value::Null);
    let mom = clerk.send("POST", uri, body).await.1;
    let join = format!("{uri}/{mom}/join");
    let pick = |id: &Value| json!({"group_id": second, "trial": true, "student_id": id});
    let alien = json!(student_id(db, "Nodira").await);
    assert_eq!(clerk.send("POST", &join, pick(&alien)).await.0, MISSING);
    let (status, got) = clerk.send("POST", &join, pick(&kid)).await;
    assert_eq!((status, &got), (OK, &kid));
    let (_, student) = owner.get(&format!("/api/students/{kid}")).await;
    assert_eq!(
        (
            &student["name"],
            student["enrolls"].as_array().unwrap().len()
        ),
        (&json!("Boshqa"), 2)
    );
    pair.push(mom);
    for x in &pair {
        let shut = format!("{uri}/{x}/archive");
        assert_eq!(
            owner.send("POST", &shut, json!({"archived": true})).await.0,
            OK
        );
    }

    // Filial xodimi o'zinikini ko'radi, raqamsiz xodim raqamni ko'rmaydi va o'chirib yubormaydi.
    let can = json!({"lidlar": 2});
    let mut lola = hire(apps, owner, "Lola", "971119999", can, &s.here).await;
    assert_eq!(names(&mut lola, "").await, ["Lid Bir"]);
    assert!(names(&mut lola, "q=981110009").await.is_empty());
    assert_eq!(lola.get(&format!("{uri}/{far}")).await.0, MISSING);
    let (_, card) = lola.get(&one).await;
    assert!(card["lead"]["phone"].is_null() && !card.to_string().contains("98111"));
    let mut blind = form("Lid Birinchi", "", &s.here);
    blind["note"] = json!("birinchi\nikkinchi");
    assert_eq!(lola.send("PUT", &one, blind).await.0, OK);
    assert_eq!(names(&mut clerk, "q=981110009").await, ["Lid Birinchi"]);
    let body = json!({"group_id": g, "trial": true});
    assert_eq!(lola.send("POST", &join, body).await.0, NO);
    let shut = format!("{one}/archive");
    assert_eq!(
        lola.send("POST", &shut, json!({"archived": true})).await.0,
        NO
    );
    // Boshqa filialning lidi jimgina chetda qoladi.
    let (_, got) = lola.send("POST", many, set("bosqich", &new)).await;
    assert_eq!(got, json!({"done": 0, "skipped": 1}));
    assert_eq!(
        owner.send("POST", &shut, json!({"archived": true})).await.0,
        OK
    );
    assert_eq!(
        names(&mut clerk, "archived=true&q=lid").await,
        ["Lid Birinchi"]
    );
    let note = json!({"text": "kech", "result_id": null, "next": null});
    assert_eq!(clerk.send("POST", &notes, note).await.0, CONFLICT);
}
