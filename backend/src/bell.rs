//! Orqadagi ishchilar uchun qo'ng'iroq. Bazaga ish faqat so'rov orqali tushadi: so'rov tugagach chalinadi, ishchi darrov uyg'onadi.
//! Ish yo'q paytda bazani so'rab turmaydi. Ikkinchi nusxa yoki o'chib qolgan ishchidan qolgan ish uchun daqiqada bir marta qarab qo'yadi.
use std::{sync::LazyLock, time::Duration};

use chrono::{DateTime, Utc};
use tokio::{
    sync::watch,
    time::{Instant, sleep, sleep_until},
};

static BELL: LazyLock<watch::Sender<()>> = LazyLock::new(|| watch::Sender::new(()));
pub fn ring() {
    BELL.send_replace(());
}

/// Qo'ng'iroqdan keyin shuncha vaqt tez-tez qaraydi: tarix 10 soniyadan keyin ketadi, navbat boshqa nusxada bo'lishi mumkin.
const AWAKE: Duration = Duration::from_secs(30);
const IDLE: Duration = Duration::from_secs(60);

pub struct Rest {
    bell: watch::Receiver<()>,
    awake: Instant,
    last: Instant,
    /// Ikki aylanish orasi bundan qisqa bo'lmaydi
    step: Duration,
}
impl Rest {
    pub fn new(step: Duration) -> Self {
        let last = Instant::now();
        Self {
            bell: BELL.subscribe(),
            awake: last + AWAKE,
            last,
            step,
        }
    }
    pub fn is_awake(&self) -> bool {
        Instant::now() < self.awake
    }
    /// `next`: navbatdagi eng yaqin ishning vaqti.
    pub async fn wait(&mut self, next: Option<DateTime<Utc>>) {
        let pause = if self.is_awake() {
            self.step
        } else {
            pause(next, Utc::now(), self.step)
        };
        tokio::select! {
            () = sleep(pause) => {}
            _ = self.bell.changed() => {
                self.awake = Instant::now() + AWAKE;
                sleep_until(self.last + self.step).await;
            }
        }
        self.last = Instant::now();
    }
}
fn pause(next: Option<DateTime<Utc>>, now: DateTime<Utc>, step: Duration) -> Duration {
    let left = next.map_or(IDLE, |at| (at - now).to_std().unwrap_or_default());
    left.clamp(step, IDLE)
}

#[test]
fn sleeps_until_the_next_job() {
    let (now, step) = (Utc::now(), Duration::from_secs(3));
    let of = |s: i64| pause(Some(now + chrono::Duration::seconds(s)), now, step).as_secs();
    assert_eq!((of(-90), of(1), of(20), of(500)), (3, 3, 20, 60));
    assert_eq!(pause(None, now, step), IDLE);
}
#[tokio::test(start_paused = true)]
async fn wakes_when_rung() {
    let mut rest = Rest::new(Duration::from_secs(3));
    let took = async |rest: &mut Rest| {
        let start = Instant::now();
        rest.wait(None).await;
        start.elapsed().as_secs()
    };
    assert_eq!(took(&mut rest).await, 3);
    sleep(AWAKE).await;
    // Boshqa sinovlar ham chalishi mumkin, shuning uchun faqat yuqori chegarasi.
    assert!(took(&mut rest).await <= 60);
    sleep(AWAKE).await;
    // Uxlab yotganda chalinsa, kutmaydi. Aylanish paytida chalingani ham yo'qolmaydi.
    ring();
    assert_eq!(took(&mut rest).await, 0);
    ring();
    assert_eq!(took(&mut rest).await, 3);
}
