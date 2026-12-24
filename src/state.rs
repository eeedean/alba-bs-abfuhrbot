use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::reminder::ReminderKey;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistentState {
    pub processed_reminders: BTreeSet<ReminderKey>,
    pub calendar_failure_warnings: BTreeSet<NaiveDate>,
}

pub struct StateStore {
    path: PathBuf,
    state: PersistentState,
}

impl StateStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, io::Error> {
        let path = path.as_ref().to_owned();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        let state = match fs::read_to_string(&path) {
            Ok(contents) => serde_json::from_str(&contents).map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidData, "reminder state file is invalid")
            })?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => PersistentState::default(),
            Err(error) => return Err(error),
        };

        Ok(Self { path, state })
    }

    pub fn state(&self) -> &PersistentState {
        &self.state
    }

    pub fn has_calendar_failure_warning(&self, date: NaiveDate) -> bool {
        self.state.calendar_failure_warnings.contains(&date)
    }

    pub fn mark_processed(&mut self, key: ReminderKey) -> Result<(), io::Error> {
        if !self.state.processed_reminders.insert(key) {
            return Ok(());
        }

        if let Err(error) = self.persist() {
            self.state.processed_reminders.remove(&key);
            return Err(error);
        }
        Ok(())
    }

    pub fn mark_calendar_failure_warning(&mut self, date: NaiveDate) -> Result<bool, io::Error> {
        if !self.state.calendar_failure_warnings.insert(date) {
            return Ok(false);
        }

        if let Err(error) = self.persist() {
            self.state.calendar_failure_warnings.remove(&date);
            return Err(error);
        }
        Ok(true)
    }

    fn persist(&self) -> Result<(), io::Error> {
        let contents = serde_json::to_vec(&self.state)
            .map_err(|_| io::Error::other("could not serialize reminder state"))?;
        let temporary_path = self.path.with_extension("json.tmp");
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(&temporary_path)?;
        file.write_all(&contents)?;
        file.sync_all()?;
        fs::rename(temporary_path, &self.path)
    }
}

#[cfg(test)]
mod tests {
    use chrono::{NaiveDate, NaiveTime};

    use crate::reminder::{ReminderKey, ReminderKind};

    use super::StateStore;

    #[test]
    fn reminder_keys_survive_a_state_store_restart() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory.path().join("state.json");
        let key = ReminderKey {
            local_date: NaiveDate::from_ymd_opt(2027, 1, 20).expect("valid test date"),
            scheduled_time: NaiveTime::from_hms_opt(17, 0, 0).expect("valid test time"),
            kind: ReminderKind::Daily,
        };

        StateStore::open(&path)
            .expect("open empty state")
            .mark_processed(key)
            .expect("persist reminder key");
        let reopened = StateStore::open(path).expect("reopen persisted state");

        assert!(reopened.state().processed_reminders.contains(&key));
    }

    #[test]
    fn old_reminder_keys_without_a_kind_default_to_daily() {
        let key: ReminderKey =
            serde_json::from_str(r#"{"local_date":"2027-01-20","scheduled_time":"17:00:00"}"#)
                .expect("old reminder key remains readable");

        assert_eq!(key.kind, ReminderKind::Daily);
    }
}
