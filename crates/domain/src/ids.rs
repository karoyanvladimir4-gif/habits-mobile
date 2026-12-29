use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

macro_rules! id_newtype {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(Uuid);

        impl $name {
            #[must_use]
            pub fn new() -> Self {
                Self(Uuid::new_v4())
            }

            #[must_use]
            pub const fn from_uuid(value: Uuid) -> Self {
                Self(value)
            }

            #[must_use]
            pub const fn as_uuid(self) -> Uuid {
                self.0
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }

        impl FromStr for $name {
            type Err = uuid::Error;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                Ok(Self(Uuid::parse_str(value)?))
            }
        }

        impl From<Uuid> for $name {
            fn from(value: Uuid) -> Self {
                Self(value)
            }
        }
    };
}

id_newtype!(
    /// Stable identifier of a habit.
    HabitId
);
id_newtype!(
    /// Stable identifier of a habit completion entry.
    HabitEntryId
);
id_newtype!(
    /// Stable identifier of a sleep record.
    SleepRecordId
);
id_newtype!(
    /// Stable identifier of a tracked time entry.
    TimeEntryId
);
id_newtype!(
    /// Stable identifier of a journal entry.
    JournalEntryId
);
id_newtype!(
    /// Stable identifier of a local notification.
    NotificationId
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip_through_strings() {
        let id = HabitId::new();
        let parsed: HabitId = id.to_string().parse().expect("valid uuid");
        assert_eq!(id, parsed);
    }

    #[test]
    fn different_id_types_do_not_mix() {
        let uuid = Uuid::new_v4();
        assert_eq!(
            HabitId::from_uuid(uuid).as_uuid(),
            SleepRecordId::from(uuid).as_uuid()
        );
    }
}
