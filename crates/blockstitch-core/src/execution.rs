//! Budget checks shared by hosts. Each host supplies time and cancellation from its scheduler.
//!
//! Use separate time types for clocks that can advance independently. Desktop input deadlines
//! must use monotonic time even if the document's simulation or presentation clock is paused.

use crate::diagnostics::RunStrand;

/// The host assigns the run and generation. Delayed results belong only to that epoch.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RunEpoch {
    pub strand: RunStrand,
    pub run: u64,
    pub generation: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interrupted {
    Cancelled,
    DeadlineExceeded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepError {
    Interrupted(Interrupted),
    Yielded,
}

/// An optional absolute deadline in one host clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Deadline<T>(Option<T>);

impl<T: Ord + Copy> Deadline<T> {
    pub const fn unbounded() -> Self {
        Self(None)
    }

    pub const fn at(time: T) -> Self {
        Self(Some(time))
    }

    /// A child can shorten its inherited deadline.
    pub fn within(self, child: Self) -> Self {
        match (self.0, child.0) {
            (Some(parent), Some(child)) => Self::at(parent.min(child)),
            (Some(_), None) => self,
            (None, _) => child,
        }
    }

    pub fn limit(self) -> Option<T> {
        self.0
    }

    /// Cancellation takes precedence when both are observed at a checkpoint.
    pub fn check(self, now: T, cancelled: bool) -> Result<(), Interrupted> {
        if cancelled {
            return Err(Interrupted::Cancelled);
        }
        if self.0.is_some_and(|limit| now >= limit) {
            return Err(Interrupted::DeadlineExceeded);
        }
        Ok(())
    }
}

/// A cooperative dispatch budget. Pass the same budget through nested steps and supply
/// the effective scope deadline at each checkpoint.
pub struct StepBudget {
    remaining: u32,
}

impl StepBudget {
    pub const fn new(steps: u32) -> Self {
        Self { remaining: steps }
    }

    pub fn remaining(&self) -> u32 {
        self.remaining
    }

    /// Charge a step only after admitting it. Before effects, recheck the deadline separately.
    pub fn start<T: Ord + Copy>(
        &mut self,
        deadline: Deadline<T>,
        now: T,
        cancelled: bool,
    ) -> Result<(), StepError> {
        deadline
            .check(now, cancelled)
            .map_err(StepError::Interrupted)?;
        let next = self.remaining.checked_sub(1).ok_or(StepError::Yielded)?;
        self.remaining = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn inherited_deadline_cannot_be_extended_or_cleared() {
        let at = Deadline::at;
        assert_eq!(at(10).within(at(12)).limit(), Some(10));
        assert_eq!(at(10).within(at(8)).limit(), Some(8));
        assert_eq!(at(10).within(Deadline::unbounded()).limit(), Some(10));
        assert_eq!(Deadline::unbounded().within(at(10)).limit(), Some(10));
        assert_eq!(
            Deadline::unbounded()
                .within(Deadline::unbounded())
                .check(100, false),
            Ok(())
        );
    }

    #[test]
    fn deadline_is_exclusive_and_cancellation_has_precedence() {
        let deadline = Deadline::at(Duration::from_millis(250));
        let checkpoint =
            |millis, cancelled| deadline.check(Duration::from_millis(millis), cancelled);
        assert_eq!(checkpoint(249, false), Ok(()));
        assert_eq!(checkpoint(250, false), Err(Interrupted::DeadlineExceeded));
        assert_eq!(checkpoint(250, true), Err(Interrupted::Cancelled));
    }

    #[test]
    fn nested_steps_share_fuel_across_scope_changes() {
        let parent = Deadline::at(10);
        let child = parent.within(Deadline::at(5));
        let mut budget = StepBudget::new(2);
        assert_eq!(budget.start(parent, 1, false), Ok(()));
        assert_eq!(
            budget.start(child, 5, false),
            Err(StepError::Interrupted(Interrupted::DeadlineExceeded))
        );
        assert_eq!(budget.remaining(), 1);
        assert_eq!(budget.start(child, 2, false), Ok(()));
        assert_eq!(child.check(3, false), Ok(()));
        assert_eq!(budget.start(parent, 3, false), Err(StepError::Yielded));
        assert_eq!(
            budget.start(parent, 4, true),
            Err(StepError::Interrupted(Interrupted::Cancelled))
        );
    }
}
