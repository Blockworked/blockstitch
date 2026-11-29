//! Block events fold into the marks a canvas shows, per document.

use blockstitch_core::diagnostics::{BlockEvent, BlockMarks, CanvasMarks, RunStrand};
use std::collections::BTreeMap;

fn at(doc: &str, strand: &str) -> RunStrand {
    RunStrand::new(doc, strand)
}

fn active(doc: &str, strand: &str, block: &str) -> BlockEvent {
    BlockEvent::Active {
        at: at(doc, strand),
        block_id: block.into(),
    }
}

#[test]
fn strands_mark_the_block_they_are_on_until_they_end() {
    let mut marks = BlockMarks::new();
    assert!(marks.apply(active("m", "1", "b1")));
    assert!(marks.apply(active("m", "2", "b1")));
    assert!(
        !marks.apply(active("m", "2", "b1")),
        "staying put is no change"
    );
    marks.apply(active("m", "2", "b2"));
    marks.apply(active("other", "1", "x"));
    assert_eq!(marks.canvas("m").running_ids, ["b1", "b2"]);
    marks.apply(BlockEvent::Ended { at: at("m", "1") });
    assert_eq!(marks.canvas("m").running_ids, ["b2"]);
    assert!(marks.is_running("m"));
    assert_eq!(marks.all().keys().collect::<Vec<_>>(), ["m", "other"]);
    marks.apply(BlockEvent::Stopped {
        document_id: "m".into(),
    });
    assert_eq!(marks.canvas("m"), CanvasMarks::default());
    assert_eq!(marks.canvas("other").running_ids, ["x"]);
}

#[test]
fn a_pause_holds_the_block_until_the_strand_moves_on() {
    let mut marks = BlockMarks::new();
    marks.apply(BlockEvent::Paused {
        at: at("m", "1"),
        block_id: "b1".into(),
    });
    let canvas = marks.canvas("m");
    assert_eq!(
        (canvas.running_ids, canvas.paused_ids),
        (vec!["b1".into()], vec!["b1".into()])
    );
    marks.apply(BlockEvent::Resumed { at: at("m", "1") });
    assert!(marks.canvas("m").paused_ids.is_empty());
    marks.apply(BlockEvent::Paused {
        at: at("m", "1"),
        block_id: "b1".into(),
    });
    marks.apply(active("m", "1", "b2"));
    let canvas = marks.canvas("m");
    assert_eq!(canvas.running_ids, ["b2"]);
    assert!(canvas.paused_ids.is_empty());
}

#[test]
fn errors_stay_after_the_strand_ends_and_clear_on_the_next_start() {
    let mut marks = BlockMarks::new();
    let error = |block: &str, message: &str| BlockEvent::Error {
        at: at("m", "1"),
        block_id: block.into(),
        message: message.into(),
    };
    marks.apply_all([
        active("m", "1", "b1"),
        error("b1", "first"),
        error("b1", "second"),
        error("b2", "other"),
        BlockEvent::Ended { at: at("m", "1") },
    ]);
    let want: BTreeMap<String, String> = [("b1", "second"), ("b2", "other")]
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .into();
    assert_eq!(marks.canvas("m").block_marks, want);
    assert!(marks.canvas("n").block_marks.is_empty());
    assert!(
        !marks.apply(error("b2", "other")),
        "the same error is no change"
    );
    assert_eq!(marks.all().len(), 1);
    assert!(marks.apply(BlockEvent::Started {
        document_id: "m".into()
    }));
    assert!(marks.canvas("m").block_marks.is_empty());
}

#[test]
fn events_and_marks_keep_their_wire_names() {
    let event: BlockEvent = serde_json::from_value(serde_json::json!({
        "event": "error",
        "at": {"document_id": "m", "strand": "1"},
        "block_id": "b1",
        "message": "boom"
    }))
    .unwrap();
    let mut marks = BlockMarks::new();
    marks.apply(event);
    assert_eq!(
        serde_json::to_value(marks.canvas("m")).unwrap(),
        serde_json::json!({"runningIds": [], "pausedIds": [], "blockMarks": {"b1": "boom"}})
    );
}
