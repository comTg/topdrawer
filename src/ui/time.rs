//! 复制时间的写法。

use jiff::{Timestamp, ZonedDateTime, tz::TimeZone};

use crate::text::tr;

/// 今天的写时刻，昨天写「昨天」，更早写日期。列表本来就按时间排，不用写得更细。
pub fn label(copied_at: i64, now: &ZonedDateTime) -> Option<String> {
    let at = Timestamp::from_second(copied_at).ok()?;
    let at = at.to_zoned_datetime(TimeZone::system());
    Some(describe(&at, now))
}

fn describe(at: &ZonedDateTime, now: &ZonedDateTime) -> String {
    let yesterday = now.date().yesterday().ok();
    if at.date() >= now.date() {
        at.strftime("%H:%M").to_string()
    } else if Some(at.date()) == yesterday {
        tr("昨天", "Yesterday").into()
    } else if at.year() == now.year() {
        at.strftime(tr("%-m月%-d日", "%b %-d")).to_string()
    } else {
        at.strftime(tr("%Y年%-m月%-d日", "%b %-d, %Y")).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::{Language, set_language};

    #[test]
    fn older_copies_get_coarser_labels() {
        let zoned =
            |text: &str| -> ZonedDateTime { format!("{text}[Asia/Shanghai]").parse().unwrap() };
        let now = zoned("2026-01-02T09:05");
        for (at, expected) in [
            ("2026-01-02T09:05", "09:05"),
            ("2026-01-02T00:00", "00:00"),
            // 不到 24 小时，但已经隔了一天。
            ("2026-01-01T23:59", "昨天"),
            ("2025-12-31T23:59", "2025年12月31日"),
            // 时钟往回调过。
            ("2026-01-02T10:00", "10:00"),
        ] {
            assert_eq!(describe(&zoned(at), &now), expected);
        }
        let later = zoned("2026-03-01T12:00");
        assert_eq!(describe(&now, &later), "1月2日");

        set_language(Language::English);
        assert_eq!(describe(&zoned("2026-01-01T23:59"), &now), "Yesterday");
        assert_eq!(describe(&zoned("2025-12-31T23:59"), &now), "Dec 31, 2025");
        assert_eq!(describe(&now, &later), "Jan 2");
    }
}
