//! Block events fold into the marks a canvas shows, per document.

use blockstitch_core::diagnostics::{
    BlockEvent, BlockMarks, BlockTrace, CallSite, CanvasMarks, RunStrand,
};
use blockstitch_core::graph::Body;
use blockstitch_core::graph::{BlockGraph, BlockKind, InputValueType, Instruction, Strand};
use blockstitch_core::value::{Evaluated, StructuredValue, Value};
use serde::{Deserialize, Serialize};
use serde_json::json;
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

#[derive(Debug, Clone, PartialEq, Hash, Deserialize, Serialize)]
enum HostBlock {
    Call(String),
    Scope(Body<Self>),
    Fail,
    Next,
}

impl BlockKind for HostBlock {
    fn visit_values_mut(&mut self, _: &mut dyn FnMut(&mut Value, InputValueType)) {}

    fn body(&self, slot: u8) -> Option<&Body<Self>> {
        match (self, slot) {
            (Self::Scope(body), 0) => Some(body),
            _ => None,
        }
    }
}

#[test]
fn a_nested_failure_keeps_its_strand_callers_and_inspector_values_after_reopen() {
    let fail = Instruction::new(HostBlock::Fail);
    let fail_id = fail.id.clone();
    let mut inner = Strand::with_instructions(
        0,
        0,
        vec![Instruction::new(HostBlock::Scope(vec![fail].into()))],
    );
    inner.id = "inner".into();
    let inner_call = Instruction::new(HostBlock::Call(inner.id.clone()));
    let inner_call_id = inner_call.id.clone();
    let outer = Strand::with_instructions(0, 0, vec![inner_call]);
    let outer_call = Instruction::new(HostBlock::Call(outer.id.clone()));
    let outer_call_id = outer_call.id.clone();
    let next = Instruction::new(HostBlock::Next);
    let graph = BlockGraph {
        strands: vec![
            Strand::with_instructions(0, 0, vec![outer_call, next]).into(),
            outer.into(),
            inner.into(),
        ],
        ..BlockGraph::new()
    };
    let saved = serde_json::to_vec(&graph).unwrap();
    let reopened: BlockGraph<HostBlock> = serde_json::from_slice(&saved).unwrap();

    let mut trace = BlockTrace::new(8, 1024);
    for document in [&graph, &reopened] {
        trace.clear();
        let mut marks = BlockMarks::new();
        let mut callers = Vec::new();
        let mut values = BTreeMap::new();
        let mut emit = |event, callers: &[CallSite], values: &BTreeMap<String, Evaluated>| {
            assert!(trace.record(&event, callers, values).unwrap());
            marks.apply(event);
        };

        let mut block = &document.strands[0].instructions[0];
        while let HostBlock::Call(target) = &block.kind {
            emit(active("doc", "first", &block.id), &callers, &values);
            callers.push(CallSite {
                document_id: "doc".into(),
                block_id: block.id.clone(),
            });
            block = &document.strand(target).unwrap().instructions[0];
        }
        let fail = &block.body(0).unwrap()[0];
        assert!(matches!(fail.kind, HostBlock::Fail));
        values.insert(
            "item".into(),
            Evaluated::Structured(StructuredValue::Record(
                [("valid".into(), json!(false)), ("length".into(), json!(0))].into(),
            )),
        );
        emit(
            BlockEvent::Paused {
                at: at("doc", "first"),
                block_id: fail.id.clone(),
            },
            &callers,
            &values,
        );
        emit(
            active("doc", "second", &fail.id),
            &callers,
            &BTreeMap::new(),
        );
        emit(
            BlockEvent::Resumed {
                at: at("doc", "first"),
            },
            &callers,
            &values,
        );
        emit(
            BlockEvent::Error {
                at: at("doc", "first"),
                block_id: fail.id.clone(),
                message: "empty item".into(),
            },
            &callers,
            &values,
        );
        let next = &document.strands[0].instructions[1];
        emit(active("doc", "first", &next.id), &[], &BTreeMap::new());

        let rows: Vec<serde_json::Value> = trace
            .entries()
            .map(|entry| serde_json::from_str(entry).unwrap())
            .collect();
        assert_eq!(rows[2]["event"], "paused");
        assert_eq!(rows[3]["at"]["strand"], "second");
        assert_eq!(rows[4]["event"], "resumed");
        assert_eq!(
            rows[5],
            json!({
                "event": "error",
                "at": {"document_id": "doc", "strand": "first"},
                "block_id": fail_id,
                "message": "empty item",
                "callers": [
                    {"document_id": "doc", "block_id": outer_call_id},
                    {"document_id": "doc", "block_id": inner_call_id},
                ],
                "values": {"item": {"kind": "Structured", "value": {"valid": false, "length": 0}}},
            }),
        );
        assert_eq!(rows[6]["block_id"], next.id);
        assert_eq!(rows[6]["callers"], json!([]));
        assert_eq!(marks.canvas("doc").block_marks[&fail_id], "empty item");
    }
}

#[test]
fn trace_keeps_the_latest_events_within_both_limits() {
    let small = active("doc", "strand", "block");
    let mut trace = BlockTrace::new(2, 150);
    let values = BTreeMap::new();
    assert!(trace.record(&small, &[], &values).unwrap());

    let oversized = BTreeMap::from([("item".into(), Evaluated::Text("🧵".repeat(100)))]);
    assert!(!trace.record(&small, &[], &oversized).unwrap());
    assert_eq!(trace.entries().len(), 1);

    for block in ["second", "third"] {
        assert!(
            trace
                .record(&active("doc", "strand", block), &[], &values)
                .unwrap()
        );
    }
    let rows: Vec<_> = trace.entries().collect();
    assert_eq!(rows.len(), 2);
    assert!(rows[0].contains("\"block_id\":\"second\""));
    assert!(rows[1].contains("\"block_id\":\"third\""));
    for (count, bytes) in [(0, 150), (2, 0)] {
        let mut disabled = BlockTrace::new(count, bytes);
        assert!(!disabled.record(&small, &[], &values).unwrap());
        assert_eq!(disabled.entries().len(), 0);
    }
}
