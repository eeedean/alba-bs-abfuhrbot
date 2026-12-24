use chrono::Utc;

use alba_bs_abfuhrbot::alba::AlbaCalendarClient;
use alba_bs_abfuhrbot::calendar::next_collection_per_fraction;
use alba_bs_abfuhrbot::command::render_upcoming;
use alba_bs_abfuhrbot::config::config_from_environment;

#[tokio::main]
async fn main() {
    let config = match config_from_environment() {
        Ok(config) => config,
        Err(errors) => {
            eprintln!("Configuration is invalid:");
            for error in errors {
                eprintln!("  - {error}");
            }
            std::process::exit(2);
        }
    };

    let client = match AlbaCalendarClient::new(config.alba_street, config.alba_house_number) {
        Ok(client) => client,
        Err(_) => {
            eprintln!("Could not create the ALBA calendar client.");
            std::process::exit(1);
        }
    };
    let collections = match client.fetch_collections().await {
        Ok(collections) => collections,
        Err(error) => {
            eprintln!("ALBA calendar refresh failed: {error}");
            std::process::exit(1);
        }
    };
    let today = Utc::now().with_timezone(&config.time_zone).date_naive();
    let upcoming = next_collection_per_fraction(&collections, today);
    println!("{}", render_upcoming(&upcoming, today));
}
