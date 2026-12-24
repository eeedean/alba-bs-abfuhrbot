use std::collections::BTreeSet;

use chrono::{Datelike, Utc};
use scraper::{Html, Selector};
use url::Url;

use crate::calendar::{CalendarError, Collection, next_collection_per_fraction, parse_ics};

const CALENDAR_PAGE_URL: &str = "https://alba-bs.de/service/abfuhrtermine.html";
const MAX_CALENDAR_VIEWS: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarPageLinks {
    pub calendar_url: String,
    pub next_page_url: Option<String>,
    pub calendar_year: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlbaError(pub String);

impl std::fmt::Display for AlbaError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for AlbaError {}

pub struct AlbaCalendarClient {
    client: reqwest::Client,
    street: String,
    house_number: String,
}

impl AlbaCalendarClient {
    pub fn new(street: String, house_number: String) -> Result<Self, AlbaError> {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(12))
            .user_agent(concat!("ALBA-BS-Abfuhrbot/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| AlbaError("Could not create the ALBA HTTP client".to_owned()))?;

        Ok(Self {
            client,
            street,
            house_number,
        })
    }

    pub async fn fetch_collections(&self) -> Result<Vec<Collection>, AlbaError> {
        let landing_page = self
            .get_text(CALENDAR_PAGE_URL, "calendar landing page")
            .await?;
        let form_action = find_form_action(&landing_page)?;
        let widget_id = find_widget_id(&landing_page)?;
        let search_url = build_street_search_url(&form_action, &self.street, widget_id)?;
        let street_results = self.post_text(&search_url, "street search").await?;
        let street_url = find_street_url(&street_results, &self.street)?;
        let house_results = self.get_text(&street_url, "house-number list").await?;
        let house_url = find_house_url(&house_results, &self.street, &self.house_number)?;
        let mut page = self.get_text(&house_url, "address calendar").await?;

        let current_year = Utc::now().with_timezone(&chrono_tz::Europe::Berlin).year();
        let mut visited_pages = BTreeSet::new();
        let mut visited_calendars = BTreeSet::new();
        let mut collections = Vec::new();

        for _ in 0..MAX_CALENDAR_VIEWS {
            let links = extract_calendar_page_links(&page)?;
            if !visited_calendars.insert(links.calendar_url.clone()) {
                break;
            }
            let ics = self
                .get_text(&links.calendar_url, "annual ICS export")
                .await?;
            collections.extend(parse_ics(&ics).map_err(calendar_error)?);

            if links.calendar_year > current_year {
                break;
            }
            let Some(next_page_url) = links.next_page_url else {
                break;
            };
            if !visited_pages.insert(next_page_url.clone()) {
                break;
            }
            page = self.get_text(&next_page_url, "next calendar view").await?;
        }

        collections.sort_by_key(|collection| (collection.date, collection.fraction));
        collections.dedup();

        let today = Utc::now()
            .with_timezone(&chrono_tz::Europe::Berlin)
            .date_naive();
        if next_collection_per_fraction(&collections, today).len() != 4 {
            return Err(AlbaError(
                "ALBA's calendars do not contain future dates for all four collection types"
                    .to_owned(),
            ));
        }

        Ok(collections)
    }

    async fn get_text(&self, url: &str, stage: &'static str) -> Result<String, AlbaError> {
        self.request_text(self.client.get(url), url, stage).await
    }

    async fn post_text(&self, url: &str, stage: &'static str) -> Result<String, AlbaError> {
        self.request_text(self.client.post(url), url, stage).await
    }

    async fn request_text(
        &self,
        request: reqwest::RequestBuilder,
        url: &str,
        stage: &'static str,
    ) -> Result<String, AlbaError> {
        ensure_alba_url(url)?;
        let response = request
            .send()
            .await
            .map_err(|_| AlbaError(format!("Could not retrieve the ALBA {stage}")))?;
        let status = response.status();
        if !status.is_success() {
            return Err(AlbaError(format!(
                "ALBA {stage} returned HTTP status {status}"
            )));
        }
        response
            .text()
            .await
            .map_err(|_| AlbaError(format!("Could not read the ALBA {stage}")))
    }
}

fn find_form_action(html: &str) -> Result<String, AlbaError> {
    let document = Html::parse_document(html);
    let selector = selector("form#mf-trash-form")?;
    let action = document
        .select(&selector)
        .next()
        .and_then(|form| form.value().attr("action"))
        .ok_or_else(|| AlbaError("ALBA calendar form was not found".to_owned()))?;
    absolute_alba_url(action)
}

fn find_widget_id(html: &str) -> Result<u32, AlbaError> {
    let pattern = regex::Regex::new(r#"var\s+id\s*=\s*['"]&id=['"]\s*\+\s*(\d+)"#)
        .map_err(|_| AlbaError("Could not prepare the ALBA calendar parser".to_owned()))?;
    let capture = pattern
        .captures(html)
        .and_then(|captures| captures.get(1))
        .ok_or_else(|| AlbaError("ALBA calendar widget identifier was not found".to_owned()))?;
    capture
        .as_str()
        .parse()
        .map_err(|_| AlbaError("ALBA returned an invalid widget identifier".to_owned()))
}

pub fn find_street_url(html: &str, street: &str) -> Result<String, AlbaError> {
    find_link_by_exact_text(html, "a.mf-trash-street", street)
        .ok_or_else(|| AlbaError("Configured street was not found in ALBA's results".to_owned()))
}

pub fn find_house_url(html: &str, street: &str, house_number: &str) -> Result<String, AlbaError> {
    let label = format!("{street} {house_number}");
    find_link_by_exact_text(html, "a.mf-trash-street-nr", &label).ok_or_else(|| {
        AlbaError("Configured house number was not found in ALBA's results".to_owned())
    })
}

pub fn extract_calendar_page_links(html: &str) -> Result<CalendarPageLinks, AlbaError> {
    let document = Html::parse_document(html);
    let ics_selector = selector("#mf-trash-download-ics-link a[href]")?;
    let ics_href = document
        .select(&ics_selector)
        .next()
        .and_then(|anchor| anchor.value().attr("href"))
        .ok_or_else(|| AlbaError("ALBA annual ICS download link was not found".to_owned()))?;
    let calendar_url = absolute_alba_url(ics_href)?;
    let calendar_year = Url::parse(&calendar_url)
        .ok()
        .and_then(|url| {
            url.query_pairs()
                .find(|(key, _)| key == "year" || key.ends_with("[mf-trash-thisyear]"))
                .and_then(|(_, value)| value.parse().ok())
        })
        .ok_or_else(|| AlbaError("ALBA ICS link has no calendar year".to_owned()))?;

    let navigation_selector = selector("nav[aria-label*='Kalender Navigation'] a[href]")?;
    let next_href = document
        .select(&navigation_selector)
        .find(|anchor| {
            anchor
                .text()
                .collect::<String>()
                .to_lowercase()
                .contains("zum nächsten zeitraum")
        })
        .and_then(|anchor| anchor.value().attr("href"))
        .map(absolute_alba_url)
        .transpose()?;

    Ok(CalendarPageLinks {
        calendar_url,
        next_page_url: next_href,
        calendar_year,
    })
}

fn build_street_search_url(
    form_action: &str,
    street: &str,
    widget_id: u32,
) -> Result<String, AlbaError> {
    let absolute_action = absolute_alba_url(form_action)?;
    let mut url = Url::parse(&absolute_action)
        .map_err(|_| AlbaError("ALBA returned an invalid search link".to_owned()))?;
    url.query_pairs_mut()
        .append_pair(
            "tx_mfabfallkalender_mfabfallkalender[mf-trash-search]",
            street,
        )
        .append_pair("id", &widget_id.to_string());
    Ok(url.to_string())
}

fn find_link_by_exact_text(html: &str, selector_text: &str, expected: &str) -> Option<String> {
    let document = Html::parse_document(html);
    let selector = Selector::parse(selector_text).ok()?;
    document.select(&selector).find_map(|anchor| {
        let label = anchor.text().collect::<String>();
        if normalize_text(&label) == normalize_text(expected) {
            anchor
                .value()
                .attr("href")
                .and_then(|href| absolute_alba_url(href).ok())
        } else {
            None
        }
    })
}

fn normalize_text(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn selector(value: &str) -> Result<Selector, AlbaError> {
    Selector::parse(value)
        .map_err(|_| AlbaError("Could not prepare the ALBA calendar parser".to_owned()))
}

fn absolute_alba_url(value: &str) -> Result<String, AlbaError> {
    let base = Url::parse("https://alba-bs.de/")
        .map_err(|_| AlbaError("Could not prepare the ALBA calendar URL".to_owned()))?;
    let url = base
        .join(value)
        .map_err(|_| AlbaError("ALBA returned an invalid calendar link".to_owned()))?;
    ensure_alba_url(url.as_str())?;
    Ok(url.to_string())
}

fn ensure_alba_url(value: &str) -> Result<(), AlbaError> {
    let url = Url::parse(value)
        .map_err(|_| AlbaError("ALBA returned an invalid calendar link".to_owned()))?;
    if url.scheme() != "https" || url.host_str() != Some("alba-bs.de") {
        return Err(AlbaError(
            "ALBA returned an unexpected calendar host".to_owned(),
        ));
    }
    Ok(())
}

fn calendar_error(_error: CalendarError) -> AlbaError {
    AlbaError("ALBA's annual ICS export could not be parsed".to_owned())
}

#[cfg(test)]
mod tests {
    use super::{
        build_street_search_url, extract_calendar_page_links, find_house_url, find_street_url,
    };

    #[test]
    fn selects_the_exact_street_and_house_number() {
        let streets = r#"
            <a class="mf-trash-street" href="/ajax?street=Example">Example Street</a>
            <a class="mf-trash-street" href="/ajax?street=Other">Example Street North</a>
        "#;
        let houses = r#"
            <a class="mf-trash-street-nr" href="/ajax?house=7">Example Street 7</a>
            <a class="mf-trash-street-nr" href="/ajax?house=70">Example Street 70</a>
        "#;

        assert_eq!(
            find_street_url(streets, "Example Street").expect("street exists"),
            "https://alba-bs.de/ajax?street=Example"
        );
        assert_eq!(
            find_house_url(houses, "Example Street", "7").expect("house exists"),
            "https://alba-bs.de/ajax?house=7"
        );
    }

    #[test]
    fn extracts_the_annual_ics_download_and_next_page() {
        let page = r#"
            <div id="mf-trash-download-ics-link">
              <a href="/calendar?action=makeical&amp;year=2027">download ICS</a>
            </div>
            <nav aria-label="Kalender Navigation oben">
              <a href="/calendar?action=datelist&amp;month=15">weiter<span class="sr-only"> zum nächsten Zeitraum</span></a>
            </nav>
        "#;

        let links = extract_calendar_page_links(page).expect("calendar links exist");

        assert_eq!(
            links.calendar_url,
            "https://alba-bs.de/calendar?action=makeical&year=2027"
        );
        assert_eq!(
            links.next_page_url.as_deref(),
            Some("https://alba-bs.de/calendar?action=datelist&month=15")
        );
        assert_eq!(links.calendar_year, 2027);
    }

    #[test]
    fn builds_the_street_search_url_from_the_relative_form_action() {
        let url = build_street_search_url(
            "/service/ajax-kalender.html?cHash=abc",
            "Example Street",
            161,
        )
        .expect("valid ALBA form action");

        assert!(url.starts_with("https://alba-bs.de/service/ajax-kalender.html?cHash=abc&"));
        assert!(url.contains("mf-trash-search"));
        assert!(url.ends_with("id=161"));
    }
}
