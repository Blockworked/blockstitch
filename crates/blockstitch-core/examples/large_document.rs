//! Deterministic neutral-host document and authoring timings for Track B.

use blockstitch_core::editor::{EditCommand, EditContext, History, PathStep, ValueLocation};
use blockstitch_core::graph::{
    BlockDef, BlockGraph, BlockKind, BlockPiece, BlockShape, Body, InputValueType, Instruction,
    Strand, from_frontend, to_frontend,
};
use blockstitch_core::value::Value;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs;
use std::hint::black_box;
use std::time::Instant;

const PROCEDURES: usize = 128;
const CALLS_PER_PROCEDURE: usize = 8;
const SAMPLES: usize = 7;
const FIRST_CALL: &str = "call-0-0";
const TARGET: &str = "procedure-127";

#[derive(Debug, Clone, PartialEq, Hash, Serialize, Deserialize)]
#[serde(tag = "type")]
enum FixtureInstruction {
    BlockHeader {
        block_id: String,
    },
    Repeat {
        count: Value,
        body: Body<FixtureInstruction>,
    },
    CallBlock {
        block_id: String,
        args: Vec<Value>,
    },
}

impl BlockKind for FixtureInstruction {
    fn is_header(&self) -> bool {
        matches!(self, Self::BlockHeader { .. })
    }

    fn block_header_id(&self) -> Option<&str> {
        match self {
            Self::BlockHeader { block_id } => Some(block_id),
            _ => None,
        }
    }

    fn body(&self, slot: u8) -> Option<&Body<Self>> {
        match (self, slot) {
            (Self::Repeat { body, .. }, 0) => Some(body),
            _ => None,
        }
    }

    fn body_mut(&mut self, slot: u8) -> Option<&mut Body<Self>> {
        match (self, slot) {
            (Self::Repeat { body, .. }, 0) => Some(body),
            _ => None,
        }
    }

    fn visit_values_mut(&mut self, f: &mut dyn FnMut(&mut Value, InputValueType)) {
        match self {
            Self::Repeat { count, .. } => f(count, InputValueType::Any),
            Self::CallBlock { args, .. } => {
                for arg in args {
                    f(arg, InputValueType::Any);
                }
            }
            Self::BlockHeader { .. } => {}
        }
    }

    fn value_slot_mut(&mut self, field: &str) -> Option<&mut Value> {
        match (self, field) {
            (Self::CallBlock { args, .. }, "CallArg:0") => args.first_mut(),
            _ => None,
        }
    }

    fn calls_block(&self, id: &str) -> bool {
        matches!(self, Self::CallBlock { block_id, .. } if block_id == id)
    }
}

fn fixture() -> BlockGraph<FixtureInstruction> {
    let mut graph = BlockGraph::new();
    for procedure in 0..PROCEDURES {
        let id = format!("procedure-{procedure}");
        let pieces = vec![
            BlockPiece::Label {
                id: format!("label-{procedure}"),
                text: format!("Procedure {procedure:03}"),
            },
            BlockPiece::Input {
                id: format!("input-{procedure}"),
                name: "amount".into(),
                component: false,
                value_type: InputValueType::Any,
                default_value: None,
                multiline: false,
                ui: None,
            },
        ];
        BlockDef::validate_pieces(&pieces).unwrap();
        graph.block_defs.push(BlockDef {
            id: id.clone(),
            identifier: id.clone(),
            description: String::new(),
            icon: String::new(),
            color: "#4C97FF".to_owned(),
            pieces,
            shape: BlockShape::Normal,
        });

        let calls = if procedure + 1 == PROCEDURES {
            Vec::new()
        } else {
            (0..CALLS_PER_PROCEDURE)
                .map(|index| Instruction {
                    id: format!("call-{procedure}-{index}"),
                    kind: FixtureInstruction::CallBlock {
                        block_id: if index == 0 {
                            TARGET.to_owned()
                        } else {
                            format!("procedure-{}", procedure + 1)
                        },
                        args: vec![Value::number(index as f64)],
                    },
                })
                .collect()
        };
        graph.push_strand(Strand {
            id: format!("strand-{procedure}"),
            x: (procedure % 8) as i32 * 850,
            y: (procedure / 8) as i32 * 1350,
            instructions: vec![
                Instruction {
                    id: format!("header-{procedure}"),
                    kind: FixtureInstruction::BlockHeader { block_id: id },
                },
                Instruction {
                    id: format!("outer-{procedure}"),
                    kind: FixtureInstruction::Repeat {
                        count: Value::number(2.0),
                        body: vec![Instruction {
                            id: format!("inner-{procedure}"),
                            kind: FixtureInstruction::Repeat {
                                count: Value::number(3.0),
                                body: calls.into(),
                            },
                        }]
                        .into(),
                    },
                },
            ]
            .into(),
        });
    }
    graph
}

fn timed<T>(f: impl FnOnce() -> T) -> (T, f64) {
    let start = Instant::now();
    let value = f();
    (value, start.elapsed().as_secs_f64() * 1000.0)
}

fn main() {
    let out = std::env::args_os()
        .nth(1)
        .expect("supply an output directory");
    let graph = fixture();
    let stored = serde_json::to_vec(&graph).unwrap();
    let front = to_frontend(&graph).unwrap();
    let front_graph: BlockGraph<FixtureInstruction> = from_frontend(front.clone()).unwrap();
    assert_eq!(serde_json::to_vec(&front_graph).unwrap(), stored);
    println!(
        "fixture: {} strands, {} instructions, {} definitions, {} persisted bytes",
        graph.strands.len(),
        graph.instruction_ids().len(),
        graph.block_defs.len(),
        stored.len()
    );

    let location = ValueLocation::Field {
        strand_id: "strand-0".into(),
        index: vec![
            PathStep::into_body(1, 0),
            PathStep::into_body(0, 0),
            PathStep::at(0),
        ],
        field_id: "CallArg:0".into(),
        path: vec![],
    };
    let mut expected: serde_json::Value = serde_json::from_slice(&stored).unwrap();
    expected["strands"][0]["instructions"][1]["kind"]["body"][0]["kind"]["body"][0]["kind"]["args"]
        [0]["value"] = json!(42.0);
    let mut edited_front = None;
    for sample in 0..SAMPLES {
        let (mut doc, load_ms) =
            timed(|| serde_json::from_slice::<BlockGraph<FixtureInstruction>>(&stored).unwrap());
        let (_, project_ms) = timed(|| black_box(to_frontend(&doc).unwrap()));

        let ((definition, references), reference_ms) = timed(|| {
            let mut references = 0;
            let mut source = false;
            doc.walk_instructions(&mut |node| {
                if node.kind.calls_block(TARGET) {
                    references += 1;
                    source |= node.id == FIRST_CALL;
                }
            });
            assert!(source);
            (
                doc.block_body(TARGET).unwrap().instructions[0].id.as_str(),
                references,
            )
        });
        assert_eq!(definition, "header-127");
        assert_eq!(references, PROCEDURES - 1 + CALLS_PER_PROCEDURE - 1);
        assert_eq!(doc.value_at(&location), Some(Value::number(0.0)));

        let mut history = History::new(100);
        let (_, edit_ms) = timed(|| {
            let prepared = doc
                .prepare_edit(
                    EditCommand::EditFieldText {
                        location: location.clone(),
                        text: "42".into(),
                    },
                    &EditContext::default(),
                )
                .unwrap();
            assert!(prepared.changes());
            assert!(history.checkpoint(doc.clone(), prepared.coalesce().cloned()));
            assert!(doc.commit_edit(prepared).changed);
        });
        assert_eq!(doc.value_at(&location), Some(Value::number(42.0)));
        let edited = serde_json::to_vec(&doc).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&edited).unwrap(),
            expected
        );

        let (doc, undo_ms) = timed(|| history.undo(doc).unwrap());
        assert_eq!(serde_json::to_vec(&doc).unwrap(), stored);
        let (doc, redo_ms) = timed(|| history.redo(doc).unwrap());
        assert_eq!(serde_json::to_vec(&doc).unwrap(), edited);
        let (save, save_ms) = timed(|| serde_json::to_vec(&doc).unwrap());
        let reopened: BlockGraph<FixtureInstruction> = serde_json::from_slice(&save).unwrap();
        assert_eq!(serde_json::to_vec(&reopened).unwrap(), edited);
        assert_eq!(reopened.instruction_ids(), graph.instruction_ids());
        assert_eq!(reopened.block_defs, graph.block_defs);
        if edited_front.is_none() {
            edited_front = Some(to_frontend(&reopened).unwrap());
        }
        println!(
            "core sample={} load_ms={load_ms:.3} project_ms={project_ms:.3} references_ms={reference_ms:.3} edit_ms={edit_ms:.3} undo_ms={undo_ms:.3} redo_ms={redo_ms:.3} save_ms={save_ms:.3}",
            sample + 1
        );
    }

    let out = std::path::PathBuf::from(out);
    fs::write(out.join("document.json"), stored).unwrap();
    fs::write(
        out.join("frontend.json"),
        serde_json::to_vec(&json!({
            "original": front,
            "edited": edited_front.unwrap(),
            "source": FIRST_CALL,
            "definition": TARGET,
            "header": "header-127",
            "query": "procedure 127"
        }))
        .unwrap(),
    )
    .unwrap();
}
