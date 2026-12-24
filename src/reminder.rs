use std::collections::BTreeSet;

use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ReminderKey {
    pub local_date: NaiveDate,
    pub scheduled_time: NaiveTime,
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
            };
            current_time >= **scheduled
                && since_scheduled < Duration::minutes(30)
                && !already_processed.contains(&key)
        })
        .map(|scheduled_time| ReminderKey {
            local_date: local_now.date(),
            scheduled_time: *scheduled_time,
        })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use chrono::{NaiveDate, NaiveDateTime, NaiveTime};

    use super::{ReminderKey, due_reminder};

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
            })
        );
    }

    #[test]
    fn reminder_is_not_due_when_no_collection_is_tomorrow_or_it_was_sent() {
        let scheduled = [NaiveTime::from_hms_opt(17, 0, 0).expect("valid time")];
        let key = ReminderKey {
            local_date: NaiveDate::from_ymd_opt(2027, 1, 20).expect("valid test date"),
            scheduled_time: scheduled[0],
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
}
