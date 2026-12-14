//! How a focus session ended.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// Ran to the end, or you pressed Finish.
    Completed,
    /// You gave it up.
    Cancelled,
    /// Something else took you away.
    Interrupted,
    /// It was left open (Tempo closed or the computer slept) and never finished.
    Abandoned,
}

impl Outcome {
    pub const ALL: [Outcome; 4] =
        [Outcome::Completed, Outcome::Interrupted, Outcome::Cancelled, Outcome::Abandoned];

    pub fn key(self) -> &'static str {
        match self {
            Outcome::Completed => "completed",
            Outcome::Cancelled => "cancelled",
            Outcome::Interrupted => "interrupted",
            Outcome::Abandoned => "abandoned",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Outcome::Completed => "Completed",
            Outcome::Cancelled => "Cancelled",
            Outcome::Interrupted => "Interrupted",
            Outcome::Abandoned => "Abandoned",
        }
    }

    /// Reads a stored outcome. Rows written by older versions have none, only a
    /// completed flag.
    pub fn from_db(key: &str, completed: bool) -> Outcome {
        Outcome::ALL
            .into_iter()
            .find(|o| o.key() == key)
            .unwrap_or(if completed { Outcome::Completed } else { Outcome::Cancelled })
    }
}
