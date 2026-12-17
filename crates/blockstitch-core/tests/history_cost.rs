//! What a checkpoint, an edit, an undo and a redo cost on large documents,
//! and how much a full undo history keeps alive (study 089).
//!
//! `cargo test -p blockstitch-core --test history_cost` checks that the
//! workload still produces byte-identical documents. Timings and heap:
//! `cargo test --release -p blockstitch-core --test history_cost -- --ignored --nocapture`

use blockstitch_core::editor::{
    EditCommand, EditContext, History, InstrPath, PathStep, ValueDestination, ValueLocation,
};
use blockstitch_core::graph::{BlockGraph, BlockKind, InputValueType, Instruction, Strand};
use blockstitch_core::sources::{Seeded, with_sources};
use blockstitch_core::value::{Op, Value};
use serde::{Deserialize, Serialize};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

// Counts live and peak heap bytes for the whole test binary.
struct Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            let now = LIVE.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
            PEAK.fetch_max(now, Ordering::Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            if new_size >= layout.size() {
                let now = LIVE.fetch_add(new_size - layout.size(), Ordering::Relaxed)
                    + (new_size - layout.size());
                PEAK.fetch_max(now, Ordering::Relaxed);
            } else {
                LIVE.fetch_sub(layout.size() - new_size, Ordering::Relaxed);
            }
        }
        p
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

#[derive(Debug, Clone, PartialEq, Hash, Serialize, Deserialize)]
enum Block {
    Start,
    Say(Value),
    Wait(Value),
    Repeat {
        count: Value,
        body: Vec<Instruction<Block>>,
    },
}

impl BlockKind for Block {
    fn visit_values_mut(&mut self, f: &mut dyn FnMut(&mut Value, InputValueType)) {
        match self {
            Block::Say(v) | Block::Wait(v) => f(v, InputValueType::Any),
            Block::Repeat { count, .. } => f(count, InputValueType::Any),
            Block::Start => {}
        }
    }
    fn is_header(&self) -> bool {
        matches!(self, Block::Start)
    }
    fn body(&self, slot: u8) -> Option<&Vec<Instruction<Block>>> {
        match (self, slot) {
            (Block::Repeat { body, .. }, 0) => Some(body),
            _ => None,
        }
    }
    fn body_mut(&mut self, slot: u8) -> Option<&mut Vec<Instruction<Block>>> {
        match (self, slot) {
            (Block::Repeat { body, .. }, 0) => Some(body),
            _ => None,
        }
    }
    fn value_slot_mut(&mut self, field: &str) -> Option<&mut Value> {
        match (self, field) {
            (Block::Say(v), "Say") | (Block::Wait(v), "Wait") => Some(v),
            (Block::Repeat { count, .. }, "Count") => Some(count),
            _ => None,
        }
    }
}

const VAR: &str = "v";

/// `v + n`: every leaf block reads the variable, so a rename touches them all.
fn reads_var(n: f64) -> Value {
    Value::Op {
        op: Op::Add,
        args: vec![Value::Var { name: VAR.into() }, Value::number(n)],
        saved: Box::new(Value::number(0.0)),
    }
}

fn leaf(i: usize) -> Instruction<Block> {
    if i.is_multiple_of(2) {
        Instruction::new(Block::Say(reads_var(i as f64)))
    } else {
        Instruction::new(Block::Wait(reads_var(i as f64)))
    }
}

fn repeat(body: Vec<Instruction<Block>>) -> Instruction<Block> {
    Instruction::new(Block::Repeat {
        count: Value::number(3.0),
        body,
    })
}

#[derive(Clone, Copy, Debug)]
enum Fixture {
    /// 40 strands of 75 blocks, bodies two deep: a macro library.
    A,
    /// One strand of 8,000 blocks nested six deep, with one flat body of 2,000.
    B,
    /// A, with every 20th step renaming the variable every leaf reads.
    C,
}

fn build(fixture: Fixture) -> BlockGraph<Block> {
    let mut graph = BlockGraph::new();
    graph.create_variable(VAR).unwrap();
    match fixture {
        Fixture::A | Fixture::C => {
            for s in 0..40 {
                // Start, six groups of 12, two trailing leaves: 75 blocks.
                let mut top = vec![Instruction::new(Block::Start)];
                for g in 0..6 {
                    let inner: Vec<_> = (0..6).map(|i| leaf(s + g + i)).collect();
                    let mid = vec![leaf(g), leaf(g + 1), repeat(inner)];
                    top.extend([leaf(g), leaf(g + 1), repeat(mid)]);
                }
                top.extend([leaf(s), leaf(s + 1)]);
                graph
                    .strands
                    .push(Strand::with_instructions(0, s as i32 * 400, top).into());
            }
        }
        Fixture::B => {
            // Six nested repeats; the innermost holds 2,000 leaves, each level
            // above it 999 more beside the next repeat.
            let mut body: Vec<_> = (0..2000).map(leaf).collect();
            for depth in 0..5 {
                let mut level: Vec<_> = (0..999).map(|i| leaf(depth + i)).collect();
                level.push(repeat(body));
                body = level;
            }
            let mut top = vec![Instruction::new(Block::Start)];
            let fill = 8000 - 1 - 6 - 2000 - 5 * 999;
            top.extend((0..fill).map(leaf));
            top.push(repeat(body));
            graph
                .strands
                .push(Strand::with_instructions(0, 0, top).into());
        }
    }
    graph
}

fn count_blocks(graph: &BlockGraph<Block>) -> usize {
    let mut n = 0;
    for strand in &graph.strands {
        for ins in &strand.instructions {
            ins.walk(&mut |_| n += 1);
        }
    }
    n
}

/// Every instruction's address, and whether it's a leaf block.
fn addresses(graph: &BlockGraph<Block>) -> Vec<(String, InstrPath, bool)> {
    fn walk(
        out: &mut Vec<(String, InstrPath, bool)>,
        strand: &str,
        list: &[Instruction<Block>],
        prefix: &InstrPath,
    ) {
        for (i, ins) in list.iter().enumerate() {
            let mut path = prefix.clone();
            path.push(PathStep::at(i));
            let is_leaf = matches!(ins.kind, Block::Say(_) | Block::Wait(_));
            out.push((strand.to_string(), path.clone(), is_leaf));
            if let Some(body) = ins.body(0) {
                let mut into = prefix.clone();
                into.push(PathStep::into_body(i, 0));
                walk(out, strand, body, &into);
            }
        }
    }
    let mut out = Vec::new();
    for strand in &graph.strands {
        walk(&mut out, &strand.id, &strand.instructions, &Vec::new());
    }
    out
}

fn field_of(graph: &BlockGraph<Block>, strand: &str, path: &InstrPath) -> &'static str {
    match graph.instruction_at(strand, path).map(|i| &i.kind) {
        Some(Block::Say(_)) => "Say",
        _ => "Wait",
    }
}

// splitmix64, so the workload is the same on every build.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// One seeded edit against `graph`, or `None` to rename (fixture C).
fn next_edit(
    rng: &mut Rng,
    graph: &BlockGraph<Block>,
    step: usize,
    fixture: Fixture,
) -> Option<EditCommand<Block>> {
    if matches!(fixture, Fixture::C) && step % 20 == 19 {
        return None;
    }
    let all = addresses(graph);
    let leaves: Vec<_> = all.iter().filter(|a| a.2).collect();
    let pick = |rng: &mut Rng| leaves[rng.below(leaves.len())].clone();
    let field = |strand: &str, path: &InstrPath| ValueLocation::Field {
        strand_id: strand.to_string(),
        index: path.clone(),
        field_id: field_of(graph, strand, path).to_string(),
        path: vec![1],
    };
    Some(match rng.below(10) {
        0..=4 => {
            let (strand, path, _) = pick(rng);
            EditCommand::EditFieldText {
                location: field(&strand, &path),
                text: format!("{}", rng.below(1000)),
            }
        }
        5 | 6 => {
            let (strand, path, _) = pick(rng);
            EditCommand::InsertInstruction {
                strand_id: strand,
                path,
                instruction: leaf(rng.below(1000)),
            }
        }
        7 | 8 => {
            let (strand, path, _) = pick(rng);
            EditCommand::RemoveInstructions {
                strand_id: strand,
                path,
                count: 1,
            }
        }
        _ => {
            let (s1, p1, _) = pick(rng);
            let (s2, p2, _) = pick(rng);
            EditCommand::MoveValue {
                from: field(&s1, &p1),
                to: ValueDestination::Slot(field(&s2, &p2)),
            }
        }
    })
}

/// FNV-1a over each step's JSON: the oracle that sharing changes nothing.
struct Digest(u64);

impl Digest {
    fn add(&mut self, graph: &BlockGraph<Block>) {
        for b in serde_json::to_string(graph).unwrap().bytes() {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(0x100_0000_01b3);
        }
    }
}

#[derive(Default)]
struct Samples {
    checkpoint: Vec<Duration>,
    commit: Vec<Duration>,
    undo: Vec<Duration>,
    redo: Vec<Duration>,
    retained: Vec<usize>,
    peak: Vec<usize>,
}

const EDITS: usize = 200;
const STEPS: usize = 50;
const LIMIT: usize = 50;

/// 200 checkpointed edits, then 50 undos and 50 redos, the way a host does
/// them: clone to checkpoint, clone the current graph to step.
fn run(fixture: Fixture, digest: Option<&mut Digest>, samples: &mut Samples) {
    let clock = chrono::NaiveDate::from_ymd_opt(2026, 12, 16)
        .unwrap()
        .and_hms_opt(12, 0, 0)
        .unwrap();
    let mut digest = digest;
    with_sources(Seeded::new(89, clock), || {
        let mut graph = build(fixture);
        let base = LIVE.load(Ordering::Relaxed);
        PEAK.store(base, Ordering::Relaxed);
        let mut history: History<BlockGraph<Block>> = History::new(LIMIT);
        let mut rng = Rng(0x0089);
        let cx = EditContext::default();
        let mut step = 0;
        let mut accepted = 0;
        while accepted < EDITS {
            let this = step;
            step += 1;
            let edit = next_edit(&mut rng, &graph, this, fixture);
            let Some(edit) = edit else {
                let t = Instant::now();
                let snapshot = graph.clone();
                samples.checkpoint.push(t.elapsed());
                history.push(snapshot);
                let t = Instant::now();
                let to = if this % 40 == 19 { "w" } else { VAR };
                let from = if to == VAR { "w" } else { VAR };
                graph.rename_variable(from, to).unwrap();
                samples.commit.push(t.elapsed());
                accepted += 1;
                if let Some(d) = digest.as_deref_mut() {
                    d.add(&graph);
                }
                continue;
            };
            let Ok(prepared) = graph.prepare_edit(edit, &cx) else {
                continue;
            };
            if !prepared.changes() {
                continue;
            }
            let t = Instant::now();
            let snapshot = graph.clone();
            samples.checkpoint.push(t.elapsed());
            history.checkpoint(snapshot, prepared.coalesce().cloned());
            let t = Instant::now();
            graph.commit_edit(prepared);
            samples.commit.push(t.elapsed());
            accepted += 1;
            if let Some(d) = digest.as_deref_mut() {
                d.add(&graph);
            }
        }
        for _ in 0..STEPS {
            let t = Instant::now();
            let current = graph.clone();
            if let Some(previous) = history.undo(current) {
                graph = previous;
            }
            samples.undo.push(t.elapsed());
            if let Some(d) = digest.as_deref_mut() {
                d.add(&graph);
            }
        }
        for _ in 0..STEPS {
            let t = Instant::now();
            let current = graph.clone();
            if let Some(next) = history.redo(current) {
                graph = next;
            }
            samples.redo.push(t.elapsed());
            if let Some(d) = digest.as_deref_mut() {
                d.add(&graph);
            }
        }
        samples
            .peak
            .push(PEAK.load(Ordering::Relaxed).saturating_sub(base));
        let with_history = LIVE.load(Ordering::Relaxed);
        drop(history);
        samples
            .retained
            .push(with_history.saturating_sub(LIVE.load(Ordering::Relaxed)));
        drop(graph);
    });
}

/// Digests recorded from the unshared control at blockstitch `bd2a8b0`.
const EXPECTED: [(Fixture, u64); 3] = [
    (Fixture::A, 0x657d_ed13_c0e2_4fd8),
    (Fixture::B, 0x45dc_9ceb_b1e9_e40d),
    (Fixture::C, 0xe36d_0746_5c23_fe0e),
];

#[test]
fn fixtures_are_the_sizes_the_study_names() {
    with_sources(Seeded::new(1, chrono::NaiveDateTime::default()), || {
        assert_eq!(count_blocks(&build(Fixture::A)), 3000);
        assert_eq!(count_blocks(&build(Fixture::B)), 8000);
    });
}

#[test]
fn a_snapshot_shares_every_strand_an_edit_leaves_alone() {
    with_sources(Seeded::new(2, chrono::NaiveDateTime::default()), || {
        let mut graph = build(Fixture::A);
        let snapshot = graph.clone();
        let id = graph.strands[3].id.clone();
        graph.strand_mut(&id).unwrap().instructions.pop();
        for (now, before) in graph.strands.iter().zip(&snapshot.strands) {
            let shared = std::sync::Arc::ptr_eq(now, before);
            assert_eq!(shared, now.id != id, "strand {}", now.id);
        }
    });
}

#[test]
fn workload_documents_match_the_control_byte_for_byte() {
    let got: Vec<_> = EXPECTED
        .iter()
        .map(|&(fixture, _)| {
            let mut digest = Digest(0xcbf2_9ce4_8422_2325);
            run(fixture, Some(&mut digest), &mut Samples::default());
            println!("{fixture:?}: {:#018x}", digest.0);
            digest.0
        })
        .collect();
    for ((fixture, expected), got) in EXPECTED.iter().zip(got) {
        assert_eq!(
            got, *expected,
            "fixture {fixture:?} drifted from the control"
        );
    }
}

fn pct(sorted: &[Duration], p: f64) -> f64 {
    let i = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted[i].as_secs_f64() * 1e3
}

fn report(name: &str, mut d: Vec<Duration>) {
    d.sort();
    println!(
        "  {name:<11} median {:>8.3} ms   p95 {:>8.3} ms",
        pct(&d, 0.5),
        pct(&d, 0.95)
    );
}

fn mb(bytes: &[usize]) -> f64 {
    let mut b = bytes.to_vec();
    b.sort();
    b[b.len() / 2] as f64 / (1024.0 * 1024.0)
}

#[test]
#[ignore = "timing run; use --release --ignored --nocapture"]
fn history_cost() {
    for fixture in [Fixture::A, Fixture::B, Fixture::C] {
        let mut samples = Samples::default();
        for _ in 0..5 {
            run(fixture, None, &mut samples);
        }
        println!("fixture {fixture:?} (5 runs)");
        report("checkpoint", samples.checkpoint);
        report("commit", samples.commit);
        report("undo", samples.undo);
        report("redo", samples.redo);
        println!(
            "  history retained {:.1} MB, peak above document {:.1} MB",
            mb(&samples.retained),
            mb(&samples.peak)
        );
    }
}
