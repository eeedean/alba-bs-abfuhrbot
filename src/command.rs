use std::collections::BTreeMap;

use chrono::{Datelike, Days, NaiveDate};

use crate::calendar::{Collection, WasteFraction};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    UpcomingAll,
    Upcoming(WasteFraction),
    Help,
}

pub fn parse_command(text: &str) -> Option<Command> {
    parse_command_for_bot(text, None)
}

pub fn parse_command_for_bot(text: &str, bot_username: Option<&str>) -> Option<Command> {
    let mut parts = text.split_whitespace();
    let raw_name = parts.next()?;
    let (name, mention) = raw_name
        .split_once('@')
        .map_or((raw_name, None), |(name, username)| (name, Some(username)));
    if mention.is_some_and(|mentioned| {
        bot_username.is_none_or(|username| !mentioned.eq_ignore_ascii_case(username))
    }) {
        return None;
    }
    let name = name.to_ascii_lowercase();

    match name.as_str() {
        "/termine" => match parts.next().map(normalize_fraction_name) {
            None => Some(Command::UpcomingAll),
            Some(Some(fraction)) if parts.next().is_none() => Some(Command::Upcoming(fraction)),
            _ => None,
        },
        "/hilfe" | "/start" => Some(Command::Help),
        _ => None,
    }
}

pub fn render_upcoming(
    collections: &BTreeMap<WasteFraction, Collection>,
    _today: NaiveDate,
) -> String {
    if collections.is_empty() {
        return "Für keine Tonne ist derzeit ein zukünftiger Abholtermin bekannt.".to_owned();
    }

    let entries = WasteFraction::ALL
        .into_iter()
        .filter_map(|fraction| {
            collections.get(&fraction).map(|collection| {
                format!(
                    "{}: {}",
                    fraction.german_name(),
                    collection.date.format("%d.%m.%Y")
                )
            })
        })
        .collect::<Vec<_>>();

    format!("Nächste Abholtermine:\n{}", entries.join("\n"))
}

pub fn render_command(
    command: Command,
    collections: &BTreeMap<WasteFraction, Collection>,
    today: NaiveDate,
) -> String {
    match command {
        Command::UpcomingAll => render_upcoming(collections, today),
        Command::Upcoming(fraction) => {
            let filtered = collections
                .get(&fraction)
                .cloned()
                .map(|collection| BTreeMap::from([(fraction, collection)]))
                .unwrap_or_default();
            render_upcoming(&filtered, today)
        }
        Command::Help => {
            "Befehle:\n/termine – nächster Termin je Tonne\n/termine wertstoff|restmuell|biomuell|papier – Termin einer Tonne".to_owned()
        }
    }
}

pub fn render_reminder(collections: &[Collection], tomorrow: NaiveDate) -> String {
    let fractions = WasteFraction::ALL
        .into_iter()
        .filter(|fraction| {
            collections
                .iter()
                .any(|collection| collection.fraction == *fraction && collection.date == tomorrow)
        })
        .map(WasteFraction::german_name)
        .collect::<Vec<_>>();

    format!(
        "Morgen ({}) werden abgeholt: {}. Bitte die Tonnen heute Abend rausstellen.",
        tomorrow.format("%d.%m.%Y"),
        fractions.join(", ")
    )
}

pub fn render_weekly_reminder(collections: &[Collection], first_day: NaiveDate) -> Option<String> {
    let last_day = first_day.checked_add_days(Days::new(6))?;
    let weekday_names = ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"];
    let mut entries = Vec::new();

    for offset in 0..7 {
        let Some(date) = first_day.checked_add_days(Days::new(offset)) else {
            break;
        };
        let fractions = WasteFraction::ALL
            .into_iter()
            .filter(|fraction| {
                collections
                    .iter()
                    .any(|collection| collection.fraction == *fraction && collection.date == date)
            })
            .map(WasteFraction::german_name)
            .collect::<Vec<_>>();

        if !fractions.is_empty() {
            entries.push(format!(
                "{}, {}: {}",
                weekday_names[date.weekday().num_days_from_monday() as usize],
                date.format("%d.%m."),
                fractions.join(", ")
            ));
        }
    }

    if entries.is_empty() {
        return None;
    }

    Some(format!(
        "Abholungen nächste Woche ({}–{}):\n{}",
        first_day.format("%d.%m.%Y"),
        last_day.format("%d.%m.%Y"),
        entries.join("\n")
    ))
}

fn normalize_fraction_name(value: &str) -> Option<WasteFraction> {
    match value.to_lowercase().as_str() {
        "wertstoff" | "lvp" => Some(WasteFraction::Wertstoff),
        "rest" | "restmuell" | "restmüll" | "restabfall" => Some(WasteFraction::Restmuell),
        "bio" | "biomuell" | "biomüll" | "biotonne" => Some(WasteFraction::Biomuell),
        "papier" | "altpapier" => Some(WasteFraction::Papier),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use chrono::NaiveDate;

    use crate::calendar::{Collection, WasteFraction};

    use super::{
        Command, parse_command, parse_command_for_bot, render_upcoming, render_weekly_reminder,
    };

    #[test]
    fn parses_all_and_fraction_specific_commands() {
        assert_eq!(parse_command("/termine"), Some(Command::UpcomingAll));
        assert_eq!(
            parse_command("/termine papier"),
            Some(Command::Upcoming(WasteFraction::Papier))
        );
    }

    #[test]
    fn accepts_only_commands_mentioning_this_bot() {
        assert_eq!(
            parse_command_for_bot("/termine@abfuhrbot", Some("abfuhrbot")),
            Some(Command::UpcomingAll)
        );
        assert_eq!(
            parse_command_for_bot("/termine@another_bot", Some("abfuhrbot")),
            None
        );
    }

    #[test]
    fn renders_a_german_reply_with_one_next_date_per_fraction() {
        let upcoming = BTreeMap::from([
            (
                WasteFraction::Wertstoff,
                Collection {
                    date: NaiveDate::from_ymd_opt(2027, 1, 21).expect("valid test date"),
                    fraction: WasteFraction::Wertstoff,
                },
            ),
            (
                WasteFraction::Papier,
                Collection {
                    date: NaiveDate::from_ymd_opt(2027, 1, 22).expect("valid test date"),
                    fraction: WasteFraction::Papier,
                },
            ),
        ]);

        let reply = render_upcoming(
            &upcoming,
            NaiveDate::from_ymd_opt(2027, 1, 20).expect("valid test date"),
        );

        assert!(reply.contains("Wertstoff: 21.01.2027"));
        assert!(reply.contains("Papier: 22.01.2027"));
    }

    #[test]
    fn renders_the_next_week_grouped_by_collection_day() {
        let first_day = NaiveDate::from_ymd_opt(2027, 1, 25).expect("valid test date");
        let collections = [
            Collection {
                date: first_day,
                fraction: WasteFraction::Restmuell,
            },
            Collection {
                date: first_day,
                fraction: WasteFraction::Biomuell,
            },
            Collection {
                date: NaiveDate::from_ymd_opt(2027, 1, 28).expect("valid test date"),
                fraction: WasteFraction::Papier,
            },
            Collection {
                date: NaiveDate::from_ymd_opt(2027, 2, 1).expect("outside next week"),
                fraction: WasteFraction::Wertstoff,
            },
        ];

        let message = render_weekly_reminder(&collections, first_day).expect("weekly collections");

        assert!(message.contains("Abholungen nächste Woche (25.01.2027–31.01.2027)"));
        assert!(message.contains("Mo, 25.01.: Restmüll, Biomüll"));
        assert!(message.contains("Do, 28.01.: Papier"));
        assert!(!message.contains("01.02."));
    }

    #[test]
    fn does_not_render_a_weekly_reminder_without_collections() {
        let first_day = NaiveDate::from_ymd_opt(2027, 1, 25).expect("valid test date");
        let collections = [Collection {
            date: NaiveDate::from_ymd_opt(2027, 2, 1).expect("outside next week"),
            fraction: WasteFraction::Wertstoff,
        }];

        assert_eq!(render_weekly_reminder(&collections, first_day), None);
    }
}
