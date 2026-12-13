//! What Linux screen readers get: AccessKit's AT-SPI layer (the kit's
//! patched copy) reads a disabled node as neither enabled nor sensitive.

use accesskit::{ActionHandler, ActionRequest, Node, NodeId, Role, Tree, TreeId, TreeUpdate};
use accesskit_atspi_common::{
    Adapter, AdapterCallback, AppContext, Event, InterfaceSet, NodeId as AtId, State, WindowBounds,
};

struct Quiet;

impl AdapterCallback for Quiet {
    fn register_interfaces(&self, _: &Adapter, _: AtId, _: InterfaceSet) {}
    fn unregister_interfaces(&self, _: &Adapter, _: AtId, _: InterfaceSet) {}
    fn emit_event(&self, _: &Adapter, _: Event) {}
}

impl ActionHandler for Quiet {
    fn do_action(&mut self, _: ActionRequest) {}
}

#[test]
fn disabled_buttons_and_menu_rows_are_not_sensitive() {
    // Undo off, Redo on, a menu row off, a check box off, a field read-only.
    let kids: Vec<(Role, bool, bool)> = vec![
        (Role::Button, true, false),
        (Role::Button, false, false),
        (Role::MenuItem, true, false),
        (Role::CheckBox, true, false),
        (Role::TextInput, false, true),
    ];
    let mut root = Node::new(Role::Window);
    root.set_children((1..=kids.len() as u64).map(NodeId).collect::<Vec<_>>());
    let mut nodes = vec![(NodeId(0), root)];
    for (i, (role, disabled, read_only)) in kids.iter().enumerate() {
        let mut n = Node::new(*role);
        n.set_label(format!("node {i}"));
        if *disabled {
            n.set_disabled();
        }
        if *read_only {
            n.set_read_only();
        }
        nodes.push((NodeId(i as u64 + 1), n));
    }
    let update = TreeUpdate {
        nodes,
        tree: Some(Tree::new(NodeId(0))),
        tree_id: TreeId::ROOT,
        focus: NodeId(0),
    };
    let context = AppContext::new(Some("kit".into()));
    let adapter = Adapter::new(
        &context,
        Quiet,
        update,
        true,
        WindowBounds::default(),
        Quiet,
    );
    let root = adapter.platform_node(adapter.root_id());
    let state = |i: usize| {
        let id = root.child_at_index(i).unwrap().unwrap();
        adapter.platform_node(id).state()
    };
    for (i, (role, disabled, read_only)) in kids.iter().enumerate() {
        let s = state(i);
        assert_eq!(
            s.contains(State::Sensitive),
            !disabled && !read_only,
            "{role:?} disabled {disabled}: {s:?}"
        );
        assert_eq!(s.contains(State::Enabled), !disabled && !read_only);
    }
    assert!(state(4).contains(State::ReadOnly));
}
