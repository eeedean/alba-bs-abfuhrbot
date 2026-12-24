use std::collections::BTreeSet;

use chrono::{Datelike, Days, Duration, NaiveDate, NaiveDateTime, NaiveTime, Weekday};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReminderKind {
    #[default]
    Daily,
    WeeklyPreview,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ReminderKey {
    pub local_date: NaiveDate,
    pub scheduled_time: NaiveTime,
    #[serde(default)]
    pub kind: ReminderKind,
}

pub fn due_reminder(
    local_now: NaiveDateTime,
    scheduled_times: &[NaiveTime],
    tomorrow_has_collections: bool,
    already_processed: &BTreeSet<ReminderKey>,
) -> Option<ReminderKey> {
    if !tomorrow_has_collections {
        return None;
    }

    scheduled_reminder(local_now, scheduled_times, already_processed)
}

pub fn scheduled_reminder(
    local_now: NaiveDateTime,
    scheduled_times: &[NaiveTime],
    already_processed: &BTreeSet<ReminderKey>,
) -> Option<ReminderKey> {
    let current_time = local_now.time();
    scheduled_times
        .iter()
        .find(|scheduled| {
            let since_scheduled = current_time.signed_duration_since(**scheduled);
            let key = ReminderKey {
                local_date: local_now.date(),
                scheduled_time: **scheduled,
                kind: ReminderKind::Daily,
            };
            current_time >= **scheduled
                && since_scheduled < Duration::minutes(30)
                && !already_processed.contains(&key)
        })
        .map(|scheduled_time| ReminderKey {
            local_date: local_now.date(),
            scheduled_time: *scheduled_time,
            kind: ReminderKind::Daily,
        })
}

pub fn scheduled_weekly_reminder(
    local_now: NaiveDateTime,
    scheduled_weekday: Weekday,
    scheduled_time: NaiveTime,
    already_processed: &BTreeSet<ReminderKey>,
) -> Option<ReminderKey> {
    let current_time = local_now.time();
    let key = ReminderKey {
        local_date: local_now.date(),
        scheduled_time,
        kind: ReminderKind::WeeklyPreview,
    };

    (local_now.weekday() == scheduled_weekday
        && current_time >= scheduled_time
        && current_time.signed_duration_since(scheduled_time) < Duration::minutes(30)
        && !already_processed.contains(&key))
    .then_some(key)
}

pub fn next_week_monday(local_date: NaiveDate) -> Option<NaiveDate> {
    let days_until_next_monday = 7 - u64::from(local_date.weekday().num_days_from_monday());
    local_date.checked_add_days(Days::new(days_until_next_monday))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use chrono::{NaiveDate, NaiveDateTime, NaiveTime, Weekday};

    use super::{
        ReminderKey, ReminderKind, due_reminder, next_week_monday, scheduled_weekly_reminder,
    };

    fn local_time(hour: u32, minute: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2027, 1, 20)
            .expect("valid test date")
            .and_hms_opt(hour, minute, 0)
            .expect("valid test time")
    }

    #[test]
    fn reminder_is_due_at_each_configured_time_when_tomorrow_has_a_pickup() {
        let scheduled = [
            NaiveTime::from_hms_opt(17, 0, 0).expect("valid time"),
            NaiveTime::from_hms_opt(22, 0, 0).expect("valid time"),
        ];

        let due = due_reminder(local_time(17, 0), &scheduled, true, &BTreeSet::new());

        assert_eq!(
            due,
            Some(ReminderKey {
                local_date: NaiveDate::from_ymd_opt(2027, 1, 20).expect("valid test date"),
                scheduled_time: scheduled[0],
                kind: ReminderKind::Daily,
            })
        );
    }

    #[test]
    fn reminder_is_not_due_when_no_collection_is_tomorrow_or_it_was_sent() {
        let scheduled = [NaiveTime::from_hms_opt(17, 0, 0).expect("valid time")];
        let key = ReminderKey {
            local_date: NaiveDate::from_ymd_opt(2027, 1, 20).expect("valid test date"),
            scheduled_time: scheduled[0],
            kind: ReminderKind::Daily,
        };
        let already_sent = BTreeSet::from([key]);

        assert_eq!(
            due_reminder(local_time(17, 0), &scheduled, false, &BTreeSet::new()),
            None
        );
        assert_eq!(
            due_reminder(local_time(17, 0), &scheduled, true, &already_sent),
            None
        );
    }

    #[test]
    fn each_configured_reminder_time_has_its_own_idempotency_key() {
        let scheduled = [
            NaiveTime::from_hms_opt(17, 0, 0).expect("valid time"),
            NaiveTime::from_hms_opt(22, 0, 0).expect("valid time"),
        ];
        let sent_at_five = ReminderKey {
            local_date: NaiveDate::from_ymd_opt(2027, 1, 20).expect("valid test date"),
            scheduled_time: scheduled[0],
            kind: ReminderKind::Daily,
        };
        let sent = BTreeSet::from([sent_at_five]);

        assert_eq!(
            due_reminder(local_time(22, 0), &scheduled, true, &sent).map(|key| key.scheduled_time),
            Some(scheduled[1])
        );
    }

    #[test]
    fn selects_a_later_due_time_when_an_earlier_time_was_processed() {
        let scheduled = [
            NaiveTime::from_hms_opt(17, 0, 0).expect("valid time"),
            NaiveTime::from_hms_opt(22, 0, 0).expect("valid time"),
        ];
        let processed = BTreeSet::from([ReminderKey {
            local_date: NaiveDate::from_ymd_opt(2027, 1, 20).expect("valid test date"),
            scheduled_time: scheduled[0],
            kind: ReminderKind::Daily,
        }]);

        assert_eq!(
            due_reminder(local_time(22, 10), &scheduled, true, &processed)
                .map(|key| key.scheduled_time),
            Some(scheduled[1])
        );
    }

    #[test]
    fn a_due_reminder_can_be_retried_during_its_grace_window() {
        let scheduled = [NaiveTime::from_hms_opt(17, 0, 0).expect("valid time")];

        assert_eq!(
            due_reminder(local_time(17, 12), &scheduled, true, &BTreeSet::new())
                .map(|key| key.scheduled_time),
            Some(scheduled[0])
        );
    }

    #[test]
    fn weekly_preview_uses_its_configured_weekday_and_time() {
        let thursday = NaiveDate::from_ymd_opt(2027, 1, 21)
            .expect("valid test date")
            .and_hms_opt(8, 57, 0)
            .expect("valid test time");
        let wednesday = NaiveDate::from_ymd_opt(2027, 1, 20)
            .expect("valid test date")
            .and_hms_opt(8, 57, 0)
            .expect("valid test time");
        let scheduled_time = NaiveTime::from_hms_opt(8, 45, 0).expect("valid time");

        let due =
            scheduled_weekly_reminder(thursday, Weekday::Thu, scheduled_time, &BTreeSet::new());

        assert_eq!(due.map(|key| key.kind), Some(ReminderKind::WeeklyPreview));
        assert_eq!(due.map(|key| key.scheduled_time), Some(scheduled_time));
        assert_eq!(
            scheduled_weekly_reminder(wednesday, Weekday::Thu, scheduled_time, &BTreeSet::new()),
            None
        );
        assert_eq!(
            scheduled_weekly_reminder(
                thursday,
                Weekday::Thu,
                scheduled_time,
                &BTreeSet::from([due.expect("Thursday reminder is due")])
            ),
            None
        );
    }

    #[test]
    fn weekly_preview_has_a_separate_key_from_the_sunday_collection_reminder() {
        let sunday = NaiveDate::from_ymd_opt(2027, 1, 24)
            .expect("valid test date")
            .and_hms_opt(17, 0, 0)
            .expect("valid test time");
        let scheduled = [NaiveTime::from_hms_opt(17, 0, 0).expect("valid time")];
        let processed = BTreeSet::new();

        let daily = due_reminder(sunday, &scheduled, true, &processed).expect("daily reminder");
        let weekly = scheduled_weekly_reminder(
            sunday,
            Weekday::Sun,
            NaiveTime::from_hms_opt(17, 0, 0).expect("valid time"),
            &processed,
        )
        .expect("weekly preview");

        assert_ne!(daily, weekly);
        assert_eq!(daily.kind, ReminderKind::Daily);
        assert_eq!(weekly.kind, ReminderKind::WeeklyPreview);
    }

    #[test]
    fn next_week_preview_starts_on_the_next_calendar_monday() {
        for day in [
            NaiveDate::from_ymd_opt(2027, 1, 18).expect("Monday"),
            NaiveDate::from_ymd_opt(2027, 1, 21).expect("Thursday"),
            NaiveDate::from_ymd_opt(2027, 1, 24).expect("Sunday"),
        ] {
            assert_eq!(
                next_week_monday(day),
                Some(NaiveDate::from_ymd_opt(2027, 1, 25).expect("next Monday"))
            );
        }
    }
}
