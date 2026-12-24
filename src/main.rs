#[tokio::main]
async fn main() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let config = match alba_bs_abfuhrbot::config::config_from_environment() {
        Ok(config) => config,
        Err(errors) => {
            eprintln!("Configuration is invalid:");
            for error in errors {
                eprintln!("  - {error}");
            }
            std::process::exit(2);
        }
    };

    if let Err(error) = alba_bs_abfuhrbot::telegram::run(config).await {
        tracing::error!(reason = %error, "Service stopped");
        std::process::exit(1);
    }
}
