use blockloom_app::{AppHandle, Backend};
use blockloom_core::project::{Project, create_project, read_project_dir};
use blockloom_core::scene::Mode;
use blockloom_core::wire::from_wire;
use serde_json::{Value, json};
use std::{fs, path::PathBuf};

fn main() {
    let output = PathBuf::from(std::env::args_os().nth(1).expect("fixture directory"));
    let fixture: Value =
        serde_json::from_slice(&fs::read(output.join("frontend.json")).unwrap()).unwrap();
    let mut project = Project::starter("Targeted reveal fixture", Mode::TwoD);
    let actor = &mut project.actors[0];
    actor.graph = from_wire(fixture["original"].clone()).unwrap();
    let actor_id = actor.id.clone();
    let path = create_project(&project, &output).unwrap();

    let backend = Backend::start(AppHandle::new(|_| {}));
    backend
        .dispatch("open_project", json!({"path": path}))
        .unwrap();
    backend
        .dispatch("select_actor", json!({"actorId": actor_id}))
        .unwrap();
    backend.dispatch("save_project", json!({})).unwrap();
    backend.dispatch("close_project", json!({})).unwrap();
    let reopened = read_project_dir(&path).unwrap();
    assert_eq!(reopened.id, project.id);
    assert_eq!(reopened.actors[0].id, actor_id);
    assert_eq!(reopened.actors[0].graph, project.actors[0].graph);

    let backend = Backend::start(AppHandle::new(|_| {}));
    backend
        .dispatch("open_project", json!({"path": path}))
        .unwrap();
    backend
        .dispatch("select_actor", json!({"actorId": actor_id}))
        .unwrap();
    let state = backend.dispatch("get_state", json!({})).unwrap();
    assert_eq!(state["selected_actor"], actor_id);
    let actor = state["project"]["actors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|actor| actor["id"] == actor_id)
        .unwrap();
    assert_eq!(actor["strands"], fixture["original"]["strands"]);
    assert_eq!(actor["block_defs"].as_array().unwrap().len(), 128);
    fs::write(output.join("blockloom-state.json"), state.to_string()).unwrap();
    backend.dispatch("close_project", json!({})).unwrap();
}
