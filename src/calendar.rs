use std::collections::BTreeMap;
use std::str::FromStr;

use chrono::NaiveDate;
use icalendar::{Calendar, Component, DatePerhapsTime};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WasteFraction {
    Wertstoff,
    Restmuell,
    Biomuell,
    Papier,
}

impl WasteFraction {
    pub const ALL: [Self; 4] = [
        Self::Wertstoff,
        Self::Restmuell,
        Self::Biomuell,
        Self::Papier,
    ];

    pub const fn german_name(self) -> &'static str {
        match self {
            Self::Wertstoff => "Wertstoff",
            Self::Restmuell => "Restmüll",
            Self::Biomuell => "Biomüll",
            Self::Papier => "Papier",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collection {
    pub date: NaiveDate,
    pub fraction: WasteFraction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarError(pub String);

impl std::fmt::Display for CalendarError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for CalendarError {}

pub fn parse_ics(source: &str) -> Result<Vec<Collection>, CalendarError> {
    let calendar = Calendar::from_str(source)
        .map_err(|_| CalendarError("ALBA returned an invalid iCalendar file".to_owned()))?;
    let mut collections = Vec::new();

    for event in calendar.events() {
        let summary = event.get_summary().unwrap_or_default();
        let Some(fraction) = fraction_from_summary(summary) else {
            continue;
        };
        let start = event.get_start().ok_or_else(|| {
            CalendarError("An ALBA collection event has no start date".to_owned())
        })?;
        let DatePerhapsTime::Date(date) = start else {
            return Err(CalendarError(
                "ALBA returned a collection event without an all-day date".to_owned(),
            ));
        };

        collections.push(Collection { date, fraction });
    }

    if collections.is_empty() {
        return Err(CalendarError(
            "ALBA's calendar contains no supported collection events".to_owned(),
        ));
    }

    collections.sort_by_key(|collection| (collection.date, collection.fraction));
    collections.dedup();
    Ok(collections)
}

pub fn next_collection_per_fraction(
    collections: &[Collection],
    after: NaiveDate,
) -> BTreeMap<WasteFraction, Collection> {
    WasteFraction::ALL
        .into_iter()
        .filter_map(|fraction| {
            collections
                .iter()
                .filter(|collection| collection.fraction == fraction && collection.date > after)
                .min_by_key(|collection| collection.date)
                .cloned()
                .map(|collection| (fraction, collection))
        })
        .collect()
}

fn fraction_from_summary(summary: &str) -> Option<WasteFraction> {
    let summary = summary.to_lowercase();
    if summary.contains("lvp") || summary.contains("wertstoff") {
        Some(WasteFraction::Wertstoff)
    } else if summary.contains("restmüll")
        || summary.contains("restmuell")
        || summary.contains("restabfall")
    {
        Some(WasteFraction::Restmuell)
    } else if summary.contains("biotonne")
        || summary.contains("bioabfall")
        || summary.contains("biomüll")
        || summary.contains("biomuell")
    {
        Some(WasteFraction::Biomuell)
    } else if summary.contains("altpapier") || summary.contains("papier") {
        Some(WasteFraction::Papier)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::{Collection, WasteFraction, next_collection_per_fraction, parse_ics};

    const FIXTURE: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nSUMMARY:LVP Abholung\r\nDTSTART;VALUE=DATE:20270121\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nSUMMARY:Restmüll Abholung\r\nDTSTART;VALUE=DATE:20270119\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nSUMMARY:Biotonne Abholung\r\nDTSTART;VALUE=DATE:20270120\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nSUMMARY:Altpapier Abholung\r\nDTSTART;VALUE=DATE:20270122\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

    fn date(value: &str) -> NaiveDate {
        NaiveDate::parse_from_str(value, "%Y-%m-%d").expect("valid test date")
    }

    #[test]
    fn parses_all_day_events_and_maps_lvp_to_wertstoff() {
        let collections = parse_ics(FIXTURE).expect("valid ALBA calendar fixture");

        assert_eq!(collections.len(), 4);
        assert!(collections.contains(&Collection {
            date: date("2027-01-21"),
            fraction: WasteFraction::Wertstoff,
        }));
        assert!(collections.contains(&Collection {
            date: date("2027-01-22"),
            fraction: WasteFraction::Papier,
        }));
    }

    #[test]
    fn returns_only_the_next_collection_for_each_fraction() {
        let collections = [
            Collection {
                date: date("2027-01-16"),
                fraction: WasteFraction::Restmuell,
            },
            Collection {
                date: date("2027-01-23"),
                fraction: WasteFraction::Restmuell,
            },
            Collection {
                date: date("2027-01-21"),
                fraction: WasteFraction::Wertstoff,
            },
        ];

        let upcoming = next_collection_per_fraction(&collections, date("2027-01-16"));

        assert_eq!(upcoming.len(), 2);
        assert_eq!(
            upcoming
                .get(&WasteFraction::Restmuell)
                .map(|item| item.date),
            Some(date("2027-01-23"))
        );
        assert_eq!(
            upcoming
                .get(&WasteFraction::Wertstoff)
                .map(|item| item.date),
            Some(date("2027-01-21"))
        );
    }
}
