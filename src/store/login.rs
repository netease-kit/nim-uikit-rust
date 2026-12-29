//! Login page state retained across account changes. The cooldown uses a
//! monotonic deadline so a sleeping window cannot leave the button disabled.
use crate::model::LoginMode;
use std::time::{Duration, Instant};

pub struct LoginOptions {
    pub fixed: bool,
    pub welcome: bool,
    pub mode: LoginMode,
}
impl LoginOptions {
    pub fn parse(mode: &str) -> Self {
        let dynamic = mode.eq_ignore_ascii_case("dynamic");
        let sms = dynamic || mode.eq_ignore_ascii_case("sms");
        Self {
            fixed: !sms && !mode.eq_ignore_ascii_case("full"),
            welcome: dynamic,
            mode: if sms {
                LoginMode::Sms
            } else {
                LoginMode::Token
            },
        }
    }
}

#[derive(Default)]
pub struct SmsStore {
    until: Option<Instant>,
}

impl SmsStore {
    pub fn sent(&mut self, now: Instant) {
        self.until = Some(now + Duration::from_secs(60));
    }

    pub fn remaining(&self, now: Instant) -> u32 {
        self.until.map_or(0, |until| {
            until.saturating_duration_since(now).as_secs_f64().ceil() as u32
        })
    }

    pub fn valid_mobile(value: &str) -> bool {
        if value.len() != 11 || !value.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        matches!(&value.as_bytes()[..3],
            [b'1', b'3' | b'8', _] |
            [b'1', b'4', b'0' | b'1' | b'4'..=b'9'] |
            [b'1', b'5' | b'9', b'0'..=b'3' | b'5'..=b'9'] |
            [b'1', b'6', b'2' | b'5'..=b'7'] |
            [b'1', b'7', b'0'..=b'8'])
    }

    pub fn valid_code(code: &str) -> bool {
        (1..=8).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_digit())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn login_modes_validation_and_cooldown_survive_sleep() {
        assert!(LoginOptions::parse("fixed").fixed);
        assert_eq!(LoginOptions::parse("SMS").mode, LoginMode::Sms);
        assert!(LoginOptions::parse("dynamic").welcome);
        assert!(!LoginOptions::parse("full").fixed);
        for n in ["13800000000", "16600000000", "19900000000"] {
            assert!(SmsStore::valid_mobile(n))
        }
        for n in [
            "1380000000",
            "15400000000",
            "17900000000",
            "12800000000",
            "1380000000a",
        ] {
            assert!(!SmsStore::valid_mobile(n))
        }
        assert!(
            SmsStore::valid_code("01234567")
                && !SmsStore::valid_code("12e3")
                && !SmsStore::valid_code("123456789")
        );
        let now = Instant::now();
        let mut timer = SmsStore::default();
        timer.sent(now);
        assert_eq!(timer.remaining(now), 60);
        assert_eq!(timer.remaining(now + Duration::from_millis(59500)), 1);
        assert_eq!(timer.remaining(now + Duration::from_secs(100)), 0);
    }
}
