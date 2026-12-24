use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use teloxide::prelude::*;
use teloxide::types::BotCommand;
use tokio::sync::{Mutex, RwLock};
use tokio::time::Instant;

use crate::alba::{AlbaCalendarClient, AlbaError};
use crate::calendar::{Collection, next_collection_per_fraction};
use crate::command::{
    Command, parse_command_for_bot, render_command, render_reminder, render_weekly_reminder,
};
use crate::config::Config;
use crate::reminder::{
    ReminderKey, ReminderKind, due_reminder, next_week_monday, scheduled_reminder,
    scheduled_weekly_reminder,
};
use crate::state::StateStore;

const CALENDAR_CACHE_AGE: chrono::Duration = chrono::Duration::hours(6);
const SCHEDULER_TICK: Duration = Duration::from_secs(5);

struct CalendarCache {
    collections: Vec<Collection>,
    fetched_at: DateTime<Utc>,
}

struct BotContext {
    config: Config,
    bot: Bot,
    bot_username: String,
    alba: AlbaCalendarClient,
    calendar: RwLock<Option<CalendarCache>>,
    calendar_refresh_lock: Mutex<()>,
    calendar_warning_lock: Mutex<()>,
    state: Mutex<StateStore>,
}

pub async fn run(config: Config) -> Result<(), String> {
    let bot = Bot::new(config.telegram_bot_token.clone());
    let me = bot
        .get_me()
        .await
        .map_err(|_| "Telegram bot authentication failed".to_owned())?;
    let alba =
        AlbaCalendarClient::new(config.alba_street.clone(), config.alba_house_number.clone())
            .map_err(|error| error.to_string())?;
    let state = StateStore::open(&config.state_path)
        .map_err(|_| "Could not read or create the reminder state file".to_owned())?;

    let context = Arc::new(BotContext {
        config,
        bot: bot.clone(),
        bot_username: me.username().to_owned(),
        alba,
        calendar: RwLock::new(None),
        calendar_refresh_lock: Mutex::new(()),
        calendar_warning_lock: Mutex::new(()),
        state: Mutex::new(state),
    });

    if let Err(error) = context.refresh_calendar(true).await {
        context.report_calendar_failure(&error).await;
    }

    let commands = vec![
        BotCommand::new("termine", "Nächster Abholtermin je Tonne"),
        BotCommand::new("hilfe", "Verfügbare Befehle anzeigen"),
    ];
    if bot.set_my_commands(commands).await.is_err() {
        tracing::warn!("Could not publish the Telegram command list");
    }

    tokio::spawn(run_scheduler(Arc::clone(&context)));
    let handler = Update::filter_message().endpoint(handle_message);
    Dispatcher::builder(bot, handler)
        .dependencies(dptree::deps![context])
        .enable_ctrlc_handler()
        .build()
        .dispatch()
        .await;

    Ok(())
}

impl BotContext {
    async fn refresh_calendar(&self, force: bool) -> Result<Vec<Collection>, AlbaError> {
        let _refresh_guard = self.calendar_refresh_lock.lock().await;
        if !force {
            if let Some(cache) = self.calendar.read().await.as_ref() {
                if Utc::now().signed_duration_since(cache.fetched_at) < CALENDAR_CACHE_AGE {
                    return Ok(cache.collections.clone());
                }
            }
        }

        let collections = self.alba.fetch_collections().await?;
        *self.calendar.write().await = Some(CalendarCache {
            collections: collections.clone(),
            fetched_at: Utc::now(),
        });
        Ok(collections)
    }

    async fn report_calendar_failure(&self, error: &AlbaError) -> bool {
        let _warning_guard = self.calendar_warning_lock.lock().await;
        tracing::error!(reason = %error, "ALBA calendar refresh failed");
        let today = Utc::now()
            .with_timezone(&self.config.time_zone)
            .date_naive();
        if self.state.lock().await.has_calendar_failure_warning(today) {
            return false;
        }

        match self
            .bot
            .send_message(
                ChatId(self.config.telegram_group_chat_id),
                "⚠️ Der Abfuhrkalender konnte nicht aktualisiert werden. Die Termine wurden nicht geprüft.",
            )
            .await
        {
            Ok(_) => {
                if self
                    .state
                    .lock()
                    .await
                    .mark_calendar_failure_warning(today)
                    .is_err()
                {
                    tracing::error!("Could not persist the ALBA warning state");
                }
                true
            }
            Err(_) => {
                tracing::error!("Could not send the ALBA calendar warning to the configured group");
                false
            }
        }
    }
}

async fn handle_message(
    bot: Bot,
    message: Message,
    context: Arc<BotContext>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    if !is_allowed_group_chat(message.chat.id.0, context.config.telegram_group_chat_id) {
        return Ok(());
    }
    let Some(text) = message.text() else {
        return Ok(());
    };
    let Some(command) = parse_command_for_bot(text, Some(&context.bot_username)) else {
        return Ok(());
    };

    if command == Command::Help {
        bot.send_message(
            message.chat.id,
            render_command(command, &Default::default(), Utc::now().date_naive()),
        )
        .await?;
        return Ok(());
    }

    match context.refresh_calendar(false).await {
        Ok(collections) => {
            let today = Utc::now()
                .with_timezone(&context.config.time_zone)
                .date_naive();
            let upcoming = next_collection_per_fraction(&collections, today);
            let reply = render_command(command, &upcoming, today);
            bot.send_message(message.chat.id, reply).await?;
        }
        Err(error) => {
            if !context.report_calendar_failure(&error).await {
                bot.send_message(
                    message.chat.id,
                    "Der Abfuhrkalender ist derzeit nicht verfügbar. Bitte versuche es später erneut.",
                )
                .await?;
            }
        }
    }

    Ok(())
}

async fn run_scheduler(context: Arc<BotContext>) {
    let mut interval = tokio::time::interval(SCHEDULER_TICK);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut retry_after = BTreeMap::<ReminderKey, Instant>::new();
    let mut processed_in_memory = BTreeSet::<ReminderKey>::new();

    loop {
        interval.tick().await;
        let local_now = Utc::now()
            .with_timezone(&context.config.time_zone)
            .naive_local();
        let today = local_now.date();
        let now = Instant::now();
        retry_after.retain(|key, retry_at| key.local_date == today && *retry_at > now);
        processed_in_memory.retain(|key| key.local_date == today);
        let mut processed = context
            .state
            .lock()
            .await
            .state()
            .processed_reminders
            .clone();
        processed.extend(processed_in_memory.iter().copied());
        let mut due_keys = Vec::new();
        if let Some(key) = scheduled_reminder(local_now, &context.config.reminder_times, &processed)
        {
            due_keys.push(key);
        }
        if let Some(key) = scheduled_weekly_reminder(
            local_now,
            context.config.weekly_reminder_day,
            context.config.weekly_reminder_time,
            &processed,
        ) {
            due_keys.push(key);
        }
        if due_keys.is_empty() {
            continue;
        }

        let due_keys: Vec<_> = due_keys
            .into_iter()
            .filter(|key| {
                !retry_after
                    .get(key)
                    .is_some_and(|retry_at| *retry_at > Instant::now())
            })
            .collect();
        if due_keys.is_empty() {
            continue;
        }

        let collections = match context.refresh_calendar(true).await {
            Ok(collections) => collections,
            Err(error) => {
                context.report_calendar_failure(&error).await;
                for key in due_keys {
                    retry_after.insert(key, Instant::now() + Duration::from_secs(60));
                }
                continue;
            }
        };

        for key in due_keys {
            let message = match key.kind {
                ReminderKind::Daily => {
                    let tomorrow = key.local_date.succ_opt().expect("valid local date");
                    let has_tomorrow_collection = collections
                        .iter()
                        .any(|collection| collection.date == tomorrow);

                    if !has_tomorrow_collection {
                        mark_reminder_processed(
                            &context,
                            key,
                            &mut processed_in_memory,
                            &mut retry_after,
                        )
                        .await;
                        continue;
                    }

                    if due_reminder(local_now, &context.config.reminder_times, true, &processed)
                        .is_none()
                    {
                        continue;
                    }

                    render_reminder(&collections, tomorrow)
                }
                ReminderKind::WeeklyPreview => {
                    let first_day = next_week_monday(key.local_date).expect("valid next week date");
                    let Some(message) = render_weekly_reminder(&collections, first_day) else {
                        mark_reminder_processed(
                            &context,
                            key,
                            &mut processed_in_memory,
                            &mut retry_after,
                        )
                        .await;
                        continue;
                    };
                    message
                }
            };

            match context
                .bot
                .send_message(ChatId(context.config.telegram_group_chat_id), message)
                .await
            {
                Ok(_) => {
                    mark_reminder_processed(
                        &context,
                        key,
                        &mut processed_in_memory,
                        &mut retry_after,
                    )
                    .await;
                }
                Err(_) => {
                    tracing::error!("Could not send a collection reminder to the configured group");
                    retry_after.insert(key, Instant::now() + Duration::from_secs(60));
                }
            }
        }
    }
}

async fn mark_reminder_processed(
    context: &BotContext,
    key: ReminderKey,
    processed_in_memory: &mut BTreeSet<ReminderKey>,
    retry_after: &mut BTreeMap<ReminderKey, Instant>,
) {
    if context.state.lock().await.mark_processed(key).is_err() {
        tracing::error!("Could not persist reminder idempotency state");
    }
    processed_in_memory.insert(key);
    retry_after.remove(&key);
}

pub fn is_allowed_group_chat(incoming_chat_id: i64, configured_group_chat_id: i64) -> bool {
    incoming_chat_id == configured_group_chat_id
}

#[cfg(test)]
mod tests {
    use super::is_allowed_group_chat;

    #[test]
    fn accepts_only_the_configured_group_chat() {
        assert!(is_allowed_group_chat(-100123, -100123));
        assert!(!is_allowed_group_chat(123, -100123));
        assert!(!is_allowed_group_chat(-100456, -100123));
    }
}
