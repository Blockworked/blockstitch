//! `EditCommand::MoveInstructions`: one undo step for every block move, to
//! another stack, into a mouth or onto open canvas.

use blockstitch_core::editor::{
    BufferEffect, Created, EditCommand, EditContext, EditError, History, InstrPath,
    InstructionDestination, PathStep, canvas_edit,
};
use blockstitch_core::graph::Body;
use blockstitch_core::graph::{BlockGraph, BlockKind, InputValueType, Instruction};
use blockstitch_core::value::Value;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Hash, Serialize, Deserialize)]
enum Block {
    Start,
    Say(String),
    Repeat(Body<Block>),
}

impl BlockKind for Block {
    fn visit_values_mut(&mut self, _f: &mut dyn FnMut(&mut Value, InputValueType)) {}
    fn is_header(&self) -> bool {
        matches!(self, Block::Start)
    }
    fn body(&self, slot: u8) -> Option<&Body<Block>> {
        match (self, slot) {
            (Block::Repeat(body), 0) => Some(body),
            _ => None,
        }
    }
    fn body_mut(&mut self, slot: u8) -> Option<&mut Body<Block>> {
        match (self, slot) {
            (Block::Repeat(body), 0) => Some(body),
            _ => None,
        }
    }
}

fn say(text: &str) -> Instruction<Block> {
    Instruction::new(Block::Say(text.into()))
}

/// `main`: Start; a; Repeat { b }; c. `loose`: d; e.
fn graph() -> (BlockGraph<Block>, String, String) {
    let mut g = BlockGraph::new();
    let main = g.add_strand(
        0,
        0,
        vec![
            Instruction::new(Block::Start),
            say("a"),
            Instruction::new(Block::Repeat(vec![say("b")].into())),
            say("c"),
        ],
    );
    let loose = g.add_strand(400, 100, vec![say("d"), say("e")]);
    (g, main, loose)
}

/// Each strand's blocks as text: `Say` by its word, `Repeat` with its body.
fn shape(g: &BlockGraph<Block>) -> Vec<String> {
    fn text(list: &Body<Block>) -> String {
        list.iter()
            .map(|i| match &i.kind {
                Block::Start => "start".to_string(),
                Block::Say(t) => t.clone(),
                Block::Repeat(body) => format!("repeat[{}]", text(body)),
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
    g.strands.iter().map(|s| text(&s.instructions)).collect()
}

fn at(index: usize) -> InstrPath {
    vec![PathStep::at(index)]
}

fn in_repeat(index: usize) -> InstrPath {
    vec![PathStep::into_body(2, 0), PathStep::at(index)]
}

fn stack(strand: &str, path: InstrPath) -> InstructionDestination {
    InstructionDestination::Stack {
        strand_id: strand.into(),
        path,
        y: None,
    }
}

fn mv(strand: &str, path: InstrPath, to: InstructionDestination) -> EditCommand<Block> {
    EditCommand::MoveInstructions {
        strand_id: strand.into(),
        path,
        to,
    }
}

/// Runs `cmd` as a host does: one checkpoint, then the commit.
fn run(
    g: &mut BlockGraph<Block>,
    history: &mut History<BlockGraph<Block>>,
    cmd: EditCommand<Block>,
) -> Result<blockstitch_core::editor::EditOutcome, EditError> {
    let prepared = g.prepare_edit(cmd, &EditContext::default())?;
    if prepared.changes() {
        history.checkpoint(g.clone(), None);
    }
    Ok(g.commit_edit(prepared))
}

#[test]
fn a_tail_moves_into_another_stack_as_one_undo_step() {
    let (mut g, main, loose) = graph();
    let before = shape(&g);
    let mut history = History::new(50);
    let out = run(&mut g, &mut history, mv(&main, at(2), stack(&loose, at(1)))).unwrap();
    assert!(out.changed);
    assert_eq!(shape(&g), ["start a", "d repeat[b] c e"]);
    assert_eq!(
        out.buffers,
        [
            BufferEffect::DropStrand(main.clone()),
            BufferEffect::DropStrand(loose.clone())
        ]
    );
    let undone = history.undo(g.clone()).unwrap();
    assert_eq!(shape(&undone), before);
    assert!(!history.can_undo());
}

#[test]
fn a_block_moves_into_a_mouth_and_back_out() {
    let (mut g, main, loose) = graph();
    let mut history = History::new(50);
    run(
        &mut g,
        &mut history,
        mv(&loose, at(1), stack(&main, in_repeat(0))),
    )
    .unwrap();
    assert_eq!(shape(&g), ["start a repeat[e b] c", "d"]);
    run(
        &mut g,
        &mut history,
        mv(&main, in_repeat(1), stack(&main, at(4))),
    )
    .unwrap();
    assert_eq!(shape(&g), ["start a repeat[e] c b", "d"]);
    // Within one strand, to a spot before the tail.
    run(&mut g, &mut history, mv(&main, at(3), stack(&main, at(1)))).unwrap();
    assert_eq!(shape(&g), ["start c b a repeat[e]", "d"]);
}

#[test]
fn a_whole_strand_merged_away_is_removed_and_keeps_its_ids() {
    let (mut g, main, loose) = graph();
    let ids: Vec<String> = g.strands[1]
        .instructions
        .iter()
        .map(|i| i.id.clone())
        .collect();
    let out = g
        .apply_edit(
            mv(&loose, at(0), stack(&main, at(4))),
            &EditContext::default(),
        )
        .unwrap();
    assert!(out.changed);
    assert_eq!(shape(&g), ["start a repeat[b] c d e"]);
    assert!(g.strand(&loose).is_none());
    let moved: Vec<String> = g.strands[0]
        .instructions
        .range(4..)
        .iter()
        .map(|i| i.id.clone())
        .collect();
    assert_eq!(moved, ids);
}

#[test]
fn a_stack_put_on_top_of_another_moves_that_strand_to_y() {
    let mut g = BlockGraph::new();
    let a = g.add_strand(0, 0, vec![say("a")]);
    let b = g.add_strand(0, 300, vec![say("b")]);
    let to = InstructionDestination::Stack {
        strand_id: b.clone(),
        path: at(0),
        y: Some(240),
    };
    g.apply_edit(mv(&a, at(0), to), &EditContext::default())
        .unwrap();
    assert_eq!(shape(&g), ["a b"]);
    assert_eq!(g.strand(&b).unwrap().y, 240);
    // A `y` for a spot below the top leaves the strand where it is.
    let c = g.add_strand(500, 0, vec![say("c")]);
    let to = InstructionDestination::Stack {
        strand_id: b.clone(),
        path: at(2),
        y: Some(10),
    };
    g.apply_edit(mv(&c, at(0), to), &EditContext::default())
        .unwrap();
    assert_eq!(g.strand(&b).unwrap().y, 240);
}

#[test]
fn a_tail_dropped_on_canvas_becomes_a_new_strand() {
    let (mut g, main, _) = graph();
    let out = g
        .apply_edit(
            mv(
                &main,
                in_repeat(0),
                InstructionDestination::Canvas { x: 50, y: 60 },
            ),
            &EditContext::default(),
        )
        .unwrap();
    let [Created::Strand(id)] = out.created.as_slice() else {
        panic!("{:?}", out.created);
    };
    let s = g.strand(id).unwrap();
    assert_eq!((s.x, s.y), (50, 60));
    assert_eq!(shape(&g), ["start a repeat[] c", "d e", "b"]);
}

#[test]
fn a_whole_strand_on_canvas_just_moves() {
    let (mut g, _, loose) = graph();
    let out = g
        .apply_edit(
            mv(&loose, at(0), InstructionDestination::Canvas { x: 7, y: 8 }),
            &EditContext::default(),
        )
        .unwrap();
    assert!(out.changed && out.created.is_empty());
    let s = g.strand(&loose).unwrap();
    assert_eq!((s.x, s.y), (7, 8));
    assert_eq!(g.strands.len(), 2);
}

#[test]
fn putting_blocks_back_where_they_were_changes_nothing() {
    let (g, main, loose) = graph();
    let same = [
        mv(&main, at(2), stack(&main, at(2))),
        mv(&main, in_repeat(0), stack(&main, in_repeat(0))),
        mv(&loose, at(0), stack(&loose, at(0))),
        mv(
            &loose,
            at(0),
            InstructionDestination::Canvas { x: 400, y: 100 },
        ),
    ];
    for cmd in same {
        let prepared = g.prepare_edit(cmd, &EditContext::default()).unwrap();
        assert!(!prepared.changes());
    }
}

#[test]
fn refused_moves_leave_the_graph_untouched() {
    let (mut g, main, loose) = graph();
    let before = serde_json::to_value(&g).unwrap();
    let refused = [
        // Into its own tail.
        mv(&main, at(1), stack(&main, at(3))),
        mv(&main, at(2), stack(&main, in_repeat(1))),
        // A whole strand into itself.
        mv(&loose, at(0), stack(&loose, at(2))),
        // Above a header, or the header itself.
        mv(&loose, at(0), stack(&main, at(0))),
        mv(&main, at(0), stack(&loose, at(0))),
    ];
    for cmd in refused {
        let err = g.apply_edit(cmd, &EditContext::default()).unwrap_err();
        assert!(matches!(err, EditError::Rejected(_)), "{err:?}");
    }
    let missing = [
        mv("nope", at(0), stack(&main, at(1))),
        mv(&main, at(9), stack(&loose, at(0))),
        mv(&main, at(1), stack("nope", at(0))),
        mv(&main, at(1), stack(&loose, at(5))),
    ];
    for cmd in missing {
        let err = g.apply_edit(cmd, &EditContext::default()).unwrap_err();
        assert!(matches!(err, EditError::Missing(_)), "{err:?}");
    }
    assert_eq!(serde_json::to_value(&g).unwrap(), before);
}

#[test]
fn the_canvas_payload_names_a_target_or_a_canvas_spot() {
    let (mut g, main, loose) = graph();
    let edit = canvas_edit::<Block>(
        "move_instructions",
        &serde_json::json!({
            "strandId": loose,
            "path": [{"index": 1, "slot": null}],
            "targetId": main,
            "targetPath": [{"index": 2, "slot": 0}, {"index": 0, "slot": null}],
            "targetY": null,
        }),
    )
    .unwrap()
    .unwrap();
    edit.run(|cmd| g.apply_edit(cmd, &EditContext::default()))
        .unwrap();
    assert_eq!(shape(&g), ["start a repeat[e b] c", "d"]);
    let edit = canvas_edit::<Block>(
        "move_instructions",
        &serde_json::json!({
            "strandId": main,
            "path": [{"index": 3, "slot": null}],
            "x": 900,
            "y": 40,
        }),
    )
    .unwrap()
    .unwrap();
    edit.run(|cmd| g.apply_edit(cmd, &EditContext::default()))
        .unwrap();
    assert_eq!(shape(&g), ["start a repeat[e b]", "d", "c"]);
    assert_eq!((g.strands[2].x, g.strands[2].y), (900, 40));
}
