use blockstitch_core::graph::Strand;
use blockwork_core::config::{read_macro_file, write_macro_file};
use blockwork_model::frontend::{InstructionDto, dto_to_instruction, macro_to_dto};
use blockwork_model::macros::Macro;
use serde_json::{Value, json};
use std::{fs, path::PathBuf};

fn main() {
    let output = PathBuf::from(std::env::args_os().nth(1).expect("fixture directory"));
    let fixture: Value =
        serde_json::from_slice(&fs::read(output.join("frontend.json")).unwrap()).unwrap();
    let graph = &fixture["original"];
    let mut mac = Macro::new("Targeted reveal fixture".into(), String::new(), Vec::new());
    mac.block_defs = serde_json::from_value(graph["block_defs"].clone()).unwrap();
    mac.strands = graph["strands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|strand| {
            let instructions: Vec<InstructionDto> =
                serde_json::from_value(strand["instructions"].clone()).unwrap();
            Strand {
                id: strand["id"].as_str().unwrap().into(),
                x: i32::try_from(strand["x"].as_i64().unwrap()).unwrap(),
                y: i32::try_from(strand["y"].as_i64().unwrap()).unwrap(),
                instructions: instructions
                    .iter()
                    .map(|instruction| dto_to_instruction(instruction).unwrap())
                    .collect(),
            }
        })
        .collect();

    let saved = output.join("blockwork-macro.json");
    write_macro_file(&saved, &mac).unwrap();
    let reopened = read_macro_file(&saved).unwrap();
    assert_eq!(reopened.graph, mac.graph);
    let projected = serde_json::to_value(macro_to_dto(&reopened)).unwrap();
    assert_eq!(projected["id"], mac.id);
    assert_eq!(projected["strands"], graph["strands"]);
    assert_eq!(projected["block_defs"].as_array().unwrap().len(), 128);
    let state = json!({
        "current_macro": projected,
        "recording_phase": {"phase": "Idle"},
        "absolute_mouse_position_available": true,
        "record_mouse_movement": false,
        "record_mouse_relative": false,
        "run_log": [{
            "seq": 1,
            "macro_id": mac.id,
            "block_id": fixture["header"],
            "level": "Error",
            "message": "Definition link fixture",
            "source": mac.name,
            "time_ms": 0
        }]
    });
    fs::write(output.join("blockwork-state.json"), state.to_string()).unwrap();
}
