use super::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stage {
    #[default]
    Initialization,
    Physics,
    Candidates,
    Materialization,
    Computation,
    Reference,
    Publication,
    Harvest,
    Verification,
    Formation,
}
pub const STAGES: [&str; 10] = [
    "initialization",
    "physics",
    "candidates",
    "materialization",
    "computation",
    "reference",
    "publication",
    "harvest",
    "verification",
    "formation",
];
impl Stage {
    pub fn label(self) -> &'static str {
        STAGES[self as usize]
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Resolved,
    EpochLimit,
    EventLimit,
    NoEligible,
    Exhausted,
    Cancelled,
    Numerical,
    Invalid,
    Internal,
}
impl Event {
    pub fn classify(reason: &str) -> Self {
        match reason {
            "resolved" => Self::Resolved,
            "epoch-limit" => Self::EpochLimit,
            "event-limit" => Self::EventLimit,
            "no-eligible" => Self::NoEligible,
            "cancelled" => Self::Cancelled,
            s if s.starts_with("budget:") => Self::Exhausted,
            s if s.contains("numerical") || s.contains("nonfinite") => Self::Numerical,
            s if s.starts_with("invalid") => Self::Invalid,
            _ => Self::Internal,
        }
    }
    pub fn phase(self) -> Phase {
        match self {
            Self::Resolved | Self::EventLimit | Self::EpochLimit | Self::NoEligible => {
                Phase::Completed
            }
            Self::Exhausted => Phase::Exhausted,
            Self::Cancelled => Phase::Cancelled,
            _ => Phase::Failed,
        }
    }
}
impl Phase {
    pub fn transition(&mut self, to: Phase) -> Result<()> {
        if !matches!(
            (*self, to),
            (Self::Initialized, Self::Active)
                | (
                    Self::Active,
                    Self::Completed | Self::Exhausted | Self::Cancelled | Self::Failed
                )
        ) {
            return Err("invalid transition");
        }
        *self = to;
        Ok(())
    }
}
#[derive(Default)]
pub(crate) struct Progress {
    pub stage: Stage,
    pub reached: u16,
    pub observed: bool,
    pub stop: Option<&'static str>,
    pub deny: Option<&'static str>,
    pub terms: usize,
    pub operation: u16,
}
impl Progress {
    pub fn enter(&mut self, s: Stage) -> Result<()> {
        self.stage = s;
        self.reached |= 1 << s as usize;
        match (self.deny, s) {
            (Some("numerical"), Stage::Reference) => return Err("numerical failure"),
            (Some("invalid"), Stage::Materialization) => return Err("invalid candidate"),
            _ => (),
        }
        if self.deny == Some(s.label()) {
            return Err("budget: stage");
        }
        if self.stop == Some(s.label()) {
            self.observed = true;
            return Err("cancelled");
        }
        Ok(())
    }
}
#[cfg(test)]
#[test]
fn pending_request_cannot_replace_numerical_failure() {
    let mut progress = Progress {
        stop: Some("publication"),
        ..Progress::default()
    };
    progress.enter(Stage::Computation).unwrap();
    let err = crate::finite(f64::MAX * 2.).unwrap_err();
    assert_eq!(Event::classify(err), Event::Numerical);
    assert!(!progress.observed);
}
