//! Botga `/backup`: baza nusxasi hozir olinadi va shu buyruqqa javob bo'lib keladi.
//! Nusxani `backup` konteyneri oladi. Fayl shifrlangan, kaliti serverda yo'q.
use std::{io, time::Duration};

use reqwest::multipart::Form;
use sea_orm::DatabaseConnection;
use serde_json::json;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

use crate::{
    bot::Bot,
    look::html,
    panel::Person,
    telegram::{Message, phone_of},
};

pub(crate) fn wanted(m: &Message, bot: &Bot) -> bool {
    let word = m
        .text
        .as_deref()
        .unwrap_or_default()
        .split_whitespace()
        .next();
    let here = m.chat.r#type == "private" || bot.group == Some(m.chat.id);
    here && word.is_some_and(|w| w.split('@').next() == Some("/backup"))
}

/// Rahbar yoki hodisalar guruhining admini (dasturchi CRM'da xodim bo'lmasligi mumkin).
async fn may(db: &DatabaseConnection, bot: &Bot, m: &Message) -> bool {
    let Some(group) = bot.group else {
        return owner(db, m).await;
    };
    // Guruhda o'zini yashirib yozadigan admin.
    if m.chat.id == group && m.sender_chat.as_ref().is_some_and(|c| c.id == group) {
        return true;
    }
    let Some(from) = &m.from else { return false };
    let form = Form::new()
        .text("chat_id", group.to_string())
        .text("user_id", from.id.to_string());
    let member = bot.call("getChatMember", form).await.unwrap_or_default();
    matches!(member["status"].as_str(), Some("creator" | "administrator")) || owner(db, m).await
}
async fn owner(db: &DatabaseConnection, m: &Message) -> bool {
    let Some(from) = &m.from else { return false };
    let Ok(Some(phone)) = phone_of(db, from.id).await else {
        return false;
    };
    let who = Person::find(db, &phone).await;
    who.is_ok_and(|p| p.is_owner())
}

/// `ok`: boshlandi, `band`: hozir boshqasi olinyapti.
async fn ask(address: &str, line: &str) -> io::Result<String> {
    let mut link = TcpStream::connect(address).await?;
    link.write_all(line.as_bytes()).await?;
    let mut got = String::new();
    link.read_to_string(&mut got).await?;
    Ok(got.trim().to_owned())
}

pub(crate) async fn run(db: DatabaseConnection, bot: &Bot, m: Message) {
    let thread = m.message_thread_id.filter(|_| m.is_topic_message);
    let text = if may(&db, bot, &m).await {
        let line = format!("{} {} {}\n", m.chat.id, m.message_id, thread.unwrap_or(0));
        match timeout(Duration::from_secs(15), ask(&bot.backup, &line)).await {
            Ok(Ok(got)) if got == "ok" => "⏳ Nusxa olinyapti, tayyor bo'lsa shu yerga keladi",
            Ok(Ok(got)) if got == "band" => {
                "⏳ Oldingi nusxa hali olinyapti, birozdan keyin yozing"
            }
            other => {
                tracing::error!("nusxa so'ralmadi: {other:?}");
                "❌ Nusxa olinmadi. Serverda: scripts/loglar.sh backup"
            }
        }
    } else {
        "⛔ Baza nusxasini faqat rahbar va guruh admini oladi"
    };
    let reply = json!({"message_id": m.message_id, "allow_sending_without_reply": true});
    let mut form = Form::new()
        .text("chat_id", m.chat.id.to_string())
        .text("text", html(text))
        .text("parse_mode", "HTML")
        .text("reply_parameters", reply.to_string());
    if let Some(thread) = thread {
        form = form.text("message_thread_id", thread.to_string());
    }
    if let Err(why) = bot.call("sendMessage", form).await {
        tracing::warn!("nusxa haqida javob ketmadi: {why:?}");
    }
}
