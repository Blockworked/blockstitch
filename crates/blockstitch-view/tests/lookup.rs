//! Blocks and values are found by id and by address, inside custom
//! reporters' branches too.

use blockstitch_view::lookup::Lookup;
use blockstitch_view::rows::Registry;
use blockstitch_view::snap::Step;
use blockstitch_view::value_drag::Location;
use serde_json::{Value, json};

fn block(id: &str, arg: Value) -> Value {
    json!({"id": id, "type": "CallBlock", "block_id": "statement", "args": [arg]})
}

fn number(n: i64) -> Value {
    json!({"kind": "Number", "value": n})
}

/// A custom reporter whose second branch holds `blocks`.
fn call(blocks: Value) -> Value {
    json!({"kind": "Call", "block_id": "custom", "args": [number(7)], "branches": [[], blocks]})
}

fn branch(location: &Location, slot: usize) -> String {
    let json = json!({"location": location, "slot": slot});
    format!("@reporter-branch:{json}")
}

fn at(steps: &[(usize, Option<usize>)]) -> Vec<Step> {
    let step = |&(index, slot)| Step { index, slot };
    steps.iter().map(step).collect()
}

fn floating(id: &str) -> Location {
    Location::Floating {
        floating_id: id.into(),
        path: vec![],
    }
}

fn field(strand: &str, steps: &[(usize, Option<usize>)], path: &[usize]) -> Location {
    Location::Field {
        strand_id: strand.into(),
        index: at(steps),
        field_id: "CallArg:0".into(),
        path: path.to_vec(),
    }
}

fn graph() -> Value {
    let inner = call(json!([block("deep", number(3))]));
    let nested = json!({"id": "if", "type": "IfElse", "condition": {"kind": "Bool"},
        "then_body": [], "else_body": [block("in-else", inner)]});
    json!({
        "strands": [{"id": "main", "instructions": [
            block("first", number(1)),
            {"id": "custom", "type": "BranchCallBlock", "args": [],
                "branches": [[], [block("in-mouth", number(2))]]},
        ]}],
        "floating_values": [{"id": "mega", "x": 0, "y": 0, "value": call(json!([nested]))}],
    })
}

#[test]
fn blocks_are_found_by_strand_and_path() {
    let (registry, graph) = (Registry::default(), graph());
    let found = Lookup::graph(&registry, &graph);
    let id = |strand: &str, steps: &[_]| {
        let block = found.block(strand, &at(steps))?;
        block["id"].as_str().map(str::to_owned)
    };
    assert_eq!(id("main", &[(0, None)]).as_deref(), Some("first"));
    let mouth = [(1, Some(1)), (0, None)];
    assert_eq!(id("main", &mouth).as_deref(), Some("in-mouth"));

    let outer = branch(&floating("mega"), 1);
    let path = [(0, Some(1)), (0, None)];
    assert_eq!(id(&outer, &path).as_deref(), Some("in-else"));
    // A branch of a reporter that is itself in a branch.
    let inner = branch(&field(&outer, &path, &[]), 1);
    assert_eq!(id(&inner, &[(0, None)]).as_deref(), Some("deep"));

    // An empty branch has no blocks; one of nothing isn't there.
    assert_eq!(found.blocks(&branch(&floating("mega"), 0)), Some(&[][..]));
    assert_eq!(found.blocks(&branch(&floating("gone"), 0)), None);
    assert_eq!(id("gone", &[(0, None)]), None);
    assert_eq!(id("main", &[]), None);
}

#[test]
fn values_are_found_inside_reporter_branches() {
    let (registry, graph) = (Registry::default(), graph());
    let found = Lookup::graph(&registry, &graph);
    let outer = branch(&floating("mega"), 1);
    let path = [(0, Some(1)), (0, None)];
    let inner = branch(&field(&outer, &path, &[]), 1);
    for (location, value) in [
        (field("main", &[(0, None)], &[]), Some(1)),
        (field(&outer, &path, &[0]), Some(7)),
        (field(&inner, &[(0, None)], &[]), Some(3)),
        (field(&inner, &[(1, None)], &[]), None),
    ] {
        let expected = value.map(number);
        assert_eq!(found.value(&location), expected.as_ref(), "{location:?}");
    }
    let argument = Location::Floating {
        floating_id: "mega".into(),
        path: vec![0],
    };
    assert_eq!(found.value(&argument), Some(&number(7)));
}

#[test]
fn blocks_are_found_by_id() {
    let (registry, graph) = (Registry::default(), graph());
    let found = Lookup::graph(&registry, &graph);
    for id in ["first", "in-mouth", "if", "in-else", "deep"] {
        assert_eq!(found.find(id).map(|b| &b["id"]), Some(&json!(id)));
    }
    // Neither a strand nor a floating value is a block.
    for id in ["main", "mega", "missing"] {
        assert_eq!(found.find(id), None, "{id}");
    }
}
