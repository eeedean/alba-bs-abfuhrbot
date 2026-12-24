use std::collections::BTreeMap;
use std::path::PathBuf;

use chrono::{NaiveTime, Weekday};
use chrono_tz::Tz;

#[derive(Clone, PartialEq, Eq)]
pub struct Config {
    pub telegram_bot_token: String,
    pub telegram_group_chat_id: i64,
    pub alba_street: String,
    pub alba_house_number: String,
    pub reminder_times: Vec<NaiveTime>,
    pub weekly_reminder_day: Weekday,
    pub weekly_reminder_time: NaiveTime,
    pub time_zone: Tz,
    pub state_path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    pub variable: String,
    pub message: String,
}

impl ConfigError {
    pub fn new(variable: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            variable: variable.into(),
            message: message.into(),
        }
    }
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.variable, self.message)
    }
}

pub fn parse_config(values: &BTreeMap<String, String>) -> Result<Config, Vec<ConfigError>> {
    let mut errors = Vec::new();

    let telegram_bot_token =
        required(values, "TELEGRAM_BOT_TOKEN", &mut errors).and_then(|value| {
            let Some((bot_id, secret)) = value.split_once(':') else {
                errors.push(ConfigError::new(
                    "TELEGRAM_BOT_TOKEN",
                    "must be a Telegram bot token",
                ));
                return None;
            };
            if bot_id.is_empty()
                || !bot_id.chars().all(|character| character.is_ascii_digit())
                || secret.is_empty()
                || !secret.chars().all(|character| {
                    character.is_ascii_alphanumeric() || character == '_' || character == '-'
                })
            {
                errors.push(ConfigError::new(
                    "TELEGRAM_BOT_TOKEN",
                    "must be a Telegram bot token",
                ));
                None
            } else {
                Some(value)
            }
        });

    let telegram_group_chat_id =
        required(values, "TELEGRAM_GROUP_CHAT_ID", &mut errors).and_then(|value| {
            match value.parse::<i64>() {
                Ok(chat_id) if chat_id >= 0 => {
                    errors.push(ConfigError::new(
                        "TELEGRAM_GROUP_CHAT_ID",
                        "must be a negative group chat ID",
                    ));
                    None
                }
                Ok(chat_id) => Some(chat_id),
                Err(_) => {
                    errors.push(ConfigError::new(
                        "TELEGRAM_GROUP_CHAT_ID",
                        "must be a negative group chat ID",
                    ));
                    None
                }
            }
        });
    let alba_street = required(values, "ALBA_STREET", &mut errors);
    let alba_house_number = required(values, "ALBA_HOUSE_NUMBER", &mut errors);

    let reminder_times = match values.get("REMINDER_TIMES") {
        None => Some(vec![time("17:00"), time("22:00")]),
        Some(value) => parse_reminder_times(value, &mut errors),
    };

    let weekly_reminder_day = match values.get("WEEKLY_REMINDER_DAY") {
        None => Some(Weekday::Sun),
        Some(value) => match parse_weekday(value) {
            Some(day) => Some(day),
            None => {
                errors.push(ConfigError::new(
                    "WEEKLY_REMINDER_DAY",
                    "must be a weekday name from MONDAY through SUNDAY",
                ));
                None
            }
        },
    };

    let weekly_reminder_time = match values.get("WEEKLY_REMINDER_TIME") {
        None => Some(time("17:00")),
        Some(value) => match NaiveTime::parse_from_str(value.trim(), "%H:%M") {
            Ok(time) => Some(time),
            Err(_) => {
                errors.push(ConfigError::new(
                    "WEEKLY_REMINDER_TIME",
                    "must be a time in HH:MM format",
                ));
                None
            }
        },
    };

    let time_zone = match values.get("TIME_ZONE") {
        None => Some(chrono_tz::Europe::Berlin),
        Some(value) => match value.parse::<Tz>() {
            Ok(time_zone) => Some(time_zone),
            Err(_) => {
                errors.push(ConfigError::new(
                    "TIME_ZONE",
                    "must be a valid IANA time zone",
                ));
                None
            }
        },
    };
    let state_path = values
        .get("STATE_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("./.state/reminders.json"));

    errors.sort_by(|left, right| left.variable.cmp(&right.variable));
    if !errors.is_empty() {
        return Err(errors);
    }

    Ok(Config {
        telegram_bot_token: telegram_bot_token.expect("validated above"),
        telegram_group_chat_id: telegram_group_chat_id.expect("validated above"),
        alba_street: alba_street.expect("validated above"),
        alba_house_number: alba_house_number.expect("validated above"),
        reminder_times: reminder_times.expect("validated above"),
        weekly_reminder_day: weekly_reminder_day.expect("validated above"),
        weekly_reminder_time: weekly_reminder_time.expect("validated above"),
        time_zone: time_zone.expect("validated above"),
        state_path,
    })
}

pub fn config_from_environment() -> Result<Config, Vec<ConfigError>> {
    let values = std::env::vars().collect();
    parse_config(&values)
}

fn required(
    values: &BTreeMap<String, String>,
    variable: &str,
    errors: &mut Vec<ConfigError>,
) -> Option<String> {
    match values.get(variable).map(|value| value.trim()) {
        Some(value) if !value.is_empty() => Some(value.to_owned()),
        _ => {
            errors.push(ConfigError::new(variable, "is required"));
            None
        }
    }
}

fn parse_reminder_times(value: &str, errors: &mut Vec<ConfigError>) -> Option<Vec<NaiveTime>> {
    let mut times = Vec::new();
    let mut valid = true;

    for part in value.split(',').map(str::trim) {
        match NaiveTime::parse_from_str(part, "%H:%M") {
            Ok(time) if !times.contains(&time) => times.push(time),
            _ => valid = false,
        }
    }

    if times.is_empty() || !valid {
        errors.push(ConfigError::new(
            "REMINDER_TIMES",
            "must be a comma-separated list of unique HH:MM times",
        ));
        None
    } else {
        times.sort();
        Some(times)
    }
}

fn time(value: &str) -> NaiveTime {
    NaiveTime::parse_from_str(value, "%H:%M").expect("valid built-in reminder time")
}

fn parse_weekday(value: &str) -> Option<Weekday> {
    match value.trim().to_ascii_uppercase().as_str() {
        "MONDAY" => Some(Weekday::Mon),
        "TUESDAY" => Some(Weekday::Tue),
        "WEDNESDAY" => Some(Weekday::Wed),
        "THURSDAY" => Some(Weekday::Thu),
        "FRIDAY" => Some(Weekday::Fri),
        "SATURDAY" => Some(Weekday::Sat),
        "SUNDAY" => Some(Weekday::Sun),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use chrono::Weekday;

    use super::{parse_config, time};

    #[test]
    fn reports_every_missing_required_value_at_once() {
        let errors = parse_config(&BTreeMap::new())
            .err()
            .expect("configuration is incomplete");
        let missing: Vec<_> = errors.into_iter().map(|error| error.variable).collect();

        assert_eq!(
            missing,
            [
                "ALBA_HOUSE_NUMBER",
                "ALBA_STREET",
                "TELEGRAM_BOT_TOKEN",
                "TELEGRAM_GROUP_CHAT_ID",
            ]
        );
    }

    #[test]
    fn defaults_to_two_berlin_reminders() {
        let values = BTreeMap::from([
            (
                "TELEGRAM_BOT_TOKEN".to_owned(),
                "123456:bot_token".to_owned(),
            ),
            ("TELEGRAM_GROUP_CHAT_ID".to_owned(), "-100123".to_owned()),
            ("ALBA_STREET".to_owned(), "Example Street".to_owned()),
            ("ALBA_HOUSE_NUMBER".to_owned(), "1".to_owned()),
        ]);

        let config = parse_config(&values).expect("valid minimum configuration");

        assert_eq!(
            config
                .reminder_times
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            ["17:00:00", "22:00:00"]
        );
        assert_eq!(config.weekly_reminder_day, Weekday::Sun);
        assert_eq!(config.weekly_reminder_time.to_string(), "17:00:00");
        assert_eq!(config.time_zone.name(), "Europe/Berlin");
    }

    #[test]
    fn parses_weekly_reminder_schedule_independently() {
        let values = BTreeMap::from([
            (
                "TELEGRAM_BOT_TOKEN".to_owned(),
                "123456:bot_token".to_owned(),
            ),
            ("TELEGRAM_GROUP_CHAT_ID".to_owned(), "-100123".to_owned()),
            ("ALBA_STREET".to_owned(), "Example Street".to_owned()),
            ("ALBA_HOUSE_NUMBER".to_owned(), "1".to_owned()),
            ("REMINDER_TIMES".to_owned(), "18:00".to_owned()),
            ("WEEKLY_REMINDER_DAY".to_owned(), "thursday".to_owned()),
            ("WEEKLY_REMINDER_TIME".to_owned(), "08:45".to_owned()),
        ]);

        let config = parse_config(&values).expect("valid configuration");

        assert_eq!(config.reminder_times, [time("18:00")]);
        assert_eq!(config.weekly_reminder_day, Weekday::Thu);
        assert_eq!(config.weekly_reminder_time, time("08:45"));
    }

    #[test]
    fn aggregates_invalid_group_id_timezone_and_reminder_times() {
        let values = BTreeMap::from([
            (
                "TELEGRAM_BOT_TOKEN".to_owned(),
                "123456:bot_token".to_owned(),
            ),
            (
                "TELEGRAM_GROUP_CHAT_ID".to_owned(),
                "not-a-number".to_owned(),
            ),
            ("ALBA_STREET".to_owned(), "Example Street".to_owned()),
            ("ALBA_HOUSE_NUMBER".to_owned(), "1".to_owned()),
            ("REMINDER_TIMES".to_owned(), "17:00,late".to_owned()),
            ("WEEKLY_REMINDER_DAY".to_owned(), "FUNDAY".to_owned()),
            ("WEEKLY_REMINDER_TIME".to_owned(), "25:00".to_owned()),
            ("TIME_ZONE".to_owned(), "Mars/Phobos".to_owned()),
        ]);

        let errors = parse_config(&values)
            .err()
            .expect("invalid values are rejected");
        let variables: Vec<_> = errors.into_iter().map(|error| error.variable).collect();

        assert_eq!(
            variables,
            [
                "REMINDER_TIMES",
                "TELEGRAM_GROUP_CHAT_ID",
                "TIME_ZONE",
                "WEEKLY_REMINDER_DAY",
                "WEEKLY_REMINDER_TIME",
            ]
        );
    }

    #[test]
    fn rejects_a_private_chat_id_for_the_configured_group() {
        let values = BTreeMap::from([
            (
                "TELEGRAM_BOT_TOKEN".to_owned(),
                "123456:bot_token".to_owned(),
            ),
            ("TELEGRAM_GROUP_CHAT_ID".to_owned(), "123456".to_owned()),
            ("ALBA_STREET".to_owned(), "Example Street".to_owned()),
            ("ALBA_HOUSE_NUMBER".to_owned(), "1".to_owned()),
        ]);

        let errors = parse_config(&values)
            .err()
            .expect("private chat IDs are not groups");

        assert!(errors.iter().any(|error| {
            error.variable == "TELEGRAM_GROUP_CHAT_ID"
                && error.message.contains("negative group chat ID")
        }));
    }
}
