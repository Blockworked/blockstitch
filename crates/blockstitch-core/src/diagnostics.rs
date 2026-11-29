//! What a run reports about its blocks, keyed by authored block id, and the
//! canvas marks that follow from it. Hosts send [`BlockEvent`]s from their
//! own scheduler; [`BlockMarks`] folds them into what `BlockCanvas` shows
//! (`runningIds`, `pausedIds`, `blockMarks`).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One running strand: the document whose canvas holds its blocks (a macro,
/// an actor) and the host's name for the strand within that run.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RunStrand {
    pub document_id: String,
    pub strand: String,
}

impl RunStrand {
    pub fn new(document_id: impl Into<String>, strand: impl Into<String>) -> Self {
        Self {
            document_id: document_id.into(),
            strand: strand.into(),
        }
    }
}

/// Something a run did at a block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum BlockEvent {
    /// A new run of the document: its old error marks go.
    Started { document_id: String },
    /// The strand is now on `block_id`.
    Active { at: RunStrand, block_id: String },
    /// The strand is held at `block_id` (a breakpoint, a paused world).
    Paused { at: RunStrand, block_id: String },
    /// The strand carries on after a pause.
    Resumed { at: RunStrand },
    /// `block_id` failed. The mark stays until the document starts again.
    Error {
        at: RunStrand,
        block_id: String,
        message: String,
    },
    /// The strand finished or was stopped.
    Ended { at: RunStrand },
    /// Every strand of the document stopped at once (Stop, a reload).
    Stopped { document_id: String },
}

/// What one canvas shows, named as `BlockCanvas` names it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasMarks {
    pub running_ids: Vec<String>,
    pub paused_ids: Vec<String>,
    /// Block id -> the last error there.
    pub block_marks: BTreeMap<String, String>,
}

/// The block marks of every document, folded from events.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BlockMarks {
    active: BTreeMap<RunStrand, String>,
    paused: BTreeMap<RunStrand, String>,
    errors: BTreeMap<String, BTreeMap<String, String>>,
}

impl BlockMarks {
    pub const fn new() -> Self {
        Self {
            active: BTreeMap::new(),
            paused: BTreeMap::new(),
            errors: BTreeMap::new(),
        }
    }

    /// Folds one event in. Returns whether any canvas would change.
    pub fn apply(&mut self, event: BlockEvent) -> bool {
        fn set(map: &mut BTreeMap<RunStrand, String>, at: RunStrand, block_id: String) -> bool {
            map.insert(at, block_id.clone()).as_ref() != Some(&block_id)
        }
        match event {
            BlockEvent::Started { document_id } => self.errors.remove(&document_id).is_some(),
            BlockEvent::Active { at, block_id } => {
                let resumed = self.paused.remove(&at).is_some();
                set(&mut self.active, at, block_id) | resumed
            }
            BlockEvent::Paused { at, block_id } => {
                let moved = set(&mut self.active, at.clone(), block_id.clone());
                set(&mut self.paused, at, block_id) | moved
            }
            BlockEvent::Resumed { at } => self.paused.remove(&at).is_some(),
            BlockEvent::Error {
                at,
                block_id,
                message,
            } => {
                let marks = self.errors.entry(at.document_id).or_default();
                marks.insert(block_id, message.clone()).as_ref() != Some(&message)
            }
            BlockEvent::Ended { at } => {
                let paused = self.paused.remove(&at).is_some();
                self.active.remove(&at).is_some() | paused
            }
            BlockEvent::Stopped { document_id } => {
                let before = self.active.len() + self.paused.len();
                self.active.retain(|at, _| at.document_id != document_id);
                self.paused.retain(|at, _| at.document_id != document_id);
                self.active.len() + self.paused.len() != before
            }
        }
    }

    /// [`Self::apply`] for each event in order.
    pub fn apply_all(&mut self, events: impl IntoIterator<Item = BlockEvent>) -> bool {
        events
            .into_iter()
            .fold(false, |changed, event| self.apply(event) | changed)
    }

    /// The marks for one document's canvas. Ids are sorted and unique, so
    /// equal states compare equal.
    pub fn canvas(&self, document_id: &str) -> CanvasMarks {
        let ids = |map: &BTreeMap<RunStrand, String>| {
            let mut ids: Vec<String> = map
                .iter()
                .filter(|(at, _)| at.document_id == document_id)
                .map(|(_, id)| id.clone())
                .collect();
            ids.sort();
            ids.dedup();
            ids
        };
        CanvasMarks {
            running_ids: ids(&self.active),
            paused_ids: ids(&self.paused),
            block_marks: self.errors.get(document_id).cloned().unwrap_or_default(),
        }
    }

    /// The marks of every document that has any, by document id.
    pub fn all(&self) -> BTreeMap<String, CanvasMarks> {
        let documents = self
            .active
            .keys()
            .map(|at| &at.document_id)
            .chain(self.errors.keys());
        documents
            .map(|id| (id.clone(), self.canvas(id)))
            .filter(|(_, marks)| *marks != CanvasMarks::default())
            .collect()
    }

    /// Whether any strand of the document is running.
    pub fn is_running(&self, document_id: &str) -> bool {
        self.active.keys().any(|at| at.document_id == document_id)
    }
}
