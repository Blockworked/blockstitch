//! Holds the Rust palette model to the real `PalettePanel`:
//! `tests/parity/palette.sh` records each config's categories, sections and
//! packs, and what every query shows.

use std::collections::HashMap;

use blockstitch_view::palette::{Config, Item, ItemKind, Palette, definition_label};
use blockstitch_view::rows::{Operator, Registry, Row};
use serde::Deserialize;

#[derive(Deserialize)]
struct Dump {
    categories: Vec<String>,
    sections: Vec<SectionAt>,
    packs: Vec<PackAt>,
    queries: Vec<Query>,
    document: Document,
}

#[derive(Debug, PartialEq, Deserialize)]
struct SectionAt {
    category: String,
    title: String,
    action: String,
    items: Vec<String>,
}

#[derive(Debug, PartialEq, Deserialize)]
struct PackAt {
    id: String,
    name: String,
    blocks: Vec<String>,
}

#[derive(Debug, PartialEq, Deserialize)]
struct Query {
    query: String,
    searching: bool,
    near: bool,
    #[serde(rename = "noResults")]
    no_results: bool,
    items: Vec<String>,
    variables: Vec<String>,
    definitions: Vec<String>,
    packs: Vec<String>,
}

#[derive(Deserialize)]
struct Document {
    config: Config,
    #[serde(default)]
    rows: HashMap<String, Row>,
    #[serde(default)]
    operators: HashMap<String, Operator>,
}

fn key(i: &Item) -> String {
    let kind = match i.kind {
        ItemKind::Instruction => "instruction",
        ItemKind::Operator => "operator",
        ItemKind::Variables => "variables",
        ItemKind::Lists => "lists",
        ItemKind::Dicts => "dicts",
    };
    format!("{kind}:{}", i.name)
}

#[test]
fn every_config_matches_qml() {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/parity/fixtures/palette"
    );
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    paths.sort();
    assert!(!paths.is_empty());
    let mut bad = vec![];
    for p in &paths {
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        let dump: Dump = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
        let mut registry = Registry::default();
        registry.register_rows(dump.document.rows.clone());
        registry.register_operators(dump.document.operators.clone());
        let config = &dump.document.config;
        let palette = Palette {
            config,
            registry: &registry,
        };

        let cats: Vec<String> = palette.categories().into_iter().map(|c| c.id).collect();
        if cats != dump.categories {
            bad.push(format!(
                "{name}: categories\n  qml  {:?}\n  rust {cats:?}",
                dump.categories
            ));
        }
        let sections = palette.resolved_sections();
        let ours: Vec<SectionAt> = sections
            .iter()
            .map(|s| SectionAt {
                category: s.category.clone(),
                title: s.title.clone(),
                action: s.action.clone(),
                items: s.items.iter().map(key).collect(),
            })
            .collect();
        if ours != dump.sections {
            bad.push(format!(
                "{name}: sections\n  qml  {:?}\n  rust {ours:?}",
                dump.sections
            ));
        }
        let packs: Vec<PackAt> = palette
            .community_packs()
            .into_iter()
            .map(|p| PackAt {
                id: p.id,
                name: p.name,
                blocks: p
                    .blocks
                    .iter()
                    .map(|d| d["id"].as_str().unwrap().to_string())
                    .collect(),
            })
            .collect();
        if packs != dump.packs {
            bad.push(format!(
                "{name}: packs\n  qml  {:?}\n  rust {packs:?}",
                dump.packs
            ));
        }
        for q in &dump.queries {
            let search = palette.search(&q.query);
            let ours = Query {
                query: q.query.clone(),
                searching: search.searching(),
                near: search.near_search(),
                no_results: search.no_results(),
                items: sections
                    .iter()
                    .flat_map(|s| &s.items)
                    .filter(|i| search.item_matches(i))
                    .map(key)
                    .collect(),
                variables: config
                    .variables
                    .iter()
                    .filter(|v| search.matches(v))
                    .cloned()
                    .collect(),
                definitions: config
                    .block_definitions
                    .iter()
                    .filter(|d| search.matches(&definition_label(d)))
                    .map(|d| d["id"].as_str().unwrap().to_string())
                    .collect(),
                packs: palette
                    .community_packs()
                    .iter()
                    .filter(|p| search.matches(&p.name))
                    .map(|p| p.id.clone())
                    .collect(),
            };
            if &ours != q {
                bad.push(format!(
                    "{name}: query {:?}\n  qml  {q:?}\n  rust {ours:?}",
                    q.query
                ));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn names_rank_ahead_of_help_and_search_can_offer_creation_actions() {
    let mut registry = Registry::default();
    registry
        .help
        .insert("Forever".into(), "Repeat until stopped".into());
    registry
        .help
        .insert("Repeat".into(), "Loop a fixed number of times".into());
    let config:Config=serde_json::from_value(serde_json::json!({
        "instructionTypes":["Forever","Repeat"],
        "sections":[{"category":"flow","items":["Forever","Repeat"]},{"category":"data","action":"makeVariable","items":["@variables"]}],
        "searchActions":{"makeVariable":"save score counter"}
    })).unwrap();
    let palette = Palette {
        registry: &registry,
        config: &config,
    };
    let results = palette.results(&palette.search("repeat"));
    let names = results
        .iter()
        .flat_map(|s| s.items.iter().map(|i| i.name.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(names, ["Repeat", "Forever"]);
    assert_eq!(
        palette.matching_actions(&palette.search("score")),
        [("makeVariable".into(), "Make a Variable".into())]
    );
    assert!(palette.matching_actions(&palette.search("")).is_empty());
}
