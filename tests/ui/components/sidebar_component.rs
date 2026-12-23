use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use terminalist::entities::{label, project};
use terminalist::ui::components::{GroupKind, SidebarComponent, SidebarItemType};
use terminalist::ui::core::actions::{Action, DialogType};
use terminalist::ui::core::{Component, SidebarSelection};
use uuid::Uuid;

fn project_model(name: &str) -> project::Model {
    project::Model {
        uuid: Uuid::new_v4(),
        backend_uuid: Uuid::nil(),
        remote_id: name.to_string(),
        name: name.to_string(),
        is_favorite: false,
        is_inbox_project: false,
        order_index: 0,
        parent_uuid: None,
    }
}

fn inbox_project_model() -> project::Model {
    project::Model {
        is_inbox_project: true,
        ..project_model("Inbox")
    }
}

fn label_model(name: &str) -> label::Model {
    label::Model {
        uuid: Uuid::new_v4(),
        backend_uuid: Uuid::nil(),
        remote_id: name.to_string(),
        name: name.to_string(),
        order_index: 0,
        is_favorite: false,
    }
}

fn shift(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::SHIFT)
}

fn plain(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

/// The sidebar re-derives its highlighted row from the selection on every reload. A sync
/// returning the projects in another order used to slide the highlight onto a neighbour.
#[test]
fn selection_follows_its_project_across_a_reorder() {
    let alpha = project_model("Alpha");
    let beta = project_model("Beta");

    let mut sidebar = SidebarComponent::new();
    sidebar.set_focused(true);
    sidebar.update_data(vec![alpha.clone(), beta.clone()], Vec::new());
    sidebar.selection = SidebarSelection::Project(beta.uuid);

    // A sync hands back the same projects in a different order.
    sidebar.update_data(vec![beta.clone(), alpha.clone()], Vec::new());

    // Sorted display order is Today, Tomorrow, Upcoming, Labels, Projects, Alpha, Beta,
    // so the item before the cursor is Alpha only if the cursor is still on Beta.
    let previous = sidebar.handle_key_events(shift(KeyCode::Char('K')));
    assert!(
        matches!(previous, Action::NavigateToSidebar(SidebarSelection::Project(uuid)) if uuid == alpha.uuid),
        "expected the cursor to still be on Beta, got {previous:?}"
    );
}

/// The sidebar groups every label and every non-inbox project under collapsible
/// Labels and Projects headers, in that order, with the inbox on top.
#[test]
fn sidebar_groups_labels_and_projects() {
    let inbox = inbox_project_model();
    let alpha = project_model("Alpha");
    let beta = project_model("Beta");
    let urgent = label_model("urgent");
    let review = label_model("review");

    let mut sidebar = SidebarComponent::new();
    sidebar.update_data(vec![inbox, alpha.clone(), beta.clone()], vec![urgent.clone(), review]);

    let items = sidebar.items();
    assert_eq!(
        items.len(),
        10,
        "inbox + 3 views + Labels header + 2 labels + Projects header + 2 projects"
    );
    assert!(
        matches!(&items[0], SidebarItemType::Project { project, .. } if project.is_inbox_project),
        "the inbox renders first, got {:?}",
        items[0]
    );
    assert!(matches!(&items[1], SidebarItemType::SpecialView { name, .. } if name == "Today"));
    assert!(matches!(&items[2], SidebarItemType::SpecialView { name, .. } if name == "Tomorrow"));
    assert!(matches!(&items[3], SidebarItemType::SpecialView { name, .. } if name == "Upcoming"));
    assert!(
        matches!(
            &items[4],
            SidebarItemType::Group {
                kind: GroupKind::Labels,
                is_expanded: true
            }
        ),
        "Labels header before the labels, got {:?}",
        items[4]
    );
    assert!(matches!(&items[5], SidebarItemType::Label { label } if label.uuid == urgent.uuid));
    assert!(matches!(&items[6], SidebarItemType::Label { label, .. } if label.name == "review"));
    assert!(
        matches!(
            &items[7],
            SidebarItemType::Group {
                kind: GroupKind::Projects,
                is_expanded: true
            }
        ),
        "Projects header before the projects, got {:?}",
        items[7]
    );
    assert!(matches!(&items[8], SidebarItemType::Project { project, .. } if project.uuid == alpha.uuid));
    assert!(matches!(&items[9], SidebarItemType::Project { project, .. } if project.name == "Beta"));
}

/// H collapses the group under the cursor and L expands it again; the cursor
/// stays on the header while its rows disappear and come back.
#[test]
fn groups_collapse_with_h_and_l() {
    let inbox = inbox_project_model();
    let alpha = project_model("Alpha");
    let urgent = label_model("urgent");

    let mut sidebar = SidebarComponent::new();
    sidebar.update_data(vec![inbox, alpha], vec![urgent]);

    // Walk the cursor onto the Labels header: Today -> Tomorrow -> Upcoming
    // navigate, the third stop is the header itself.
    for _ in 0..2 {
        sidebar.handle_key_events(shift(KeyCode::Char('J')));
    }
    let stop = sidebar.handle_key_events(shift(KeyCode::Char('J')));
    assert!(
        matches!(stop, Action::None),
        "the cursor rests on the header without navigating"
    );

    sidebar.handle_key_events(plain(KeyCode::Char('H')));
    let items = sidebar.items();
    assert_eq!(
        items.len(),
        7,
        "the labels are hidden: inbox + 3 views + 2 headers + 1 project"
    );
    assert!(
        matches!(
            &items[4],
            SidebarItemType::Group {
                kind: GroupKind::Labels,
                is_expanded: false
            }
        ),
        "the Labels header stays under the cursor, got {:?}",
        items[4]
    );
    assert!(
        items.iter().all(|item| !matches!(item, SidebarItemType::Label { .. })),
        "no label renders while the group is collapsed"
    );

    sidebar.handle_key_events(plain(KeyCode::Char('L')));
    assert_eq!(
        sidebar.items().len(),
        8,
        "the labels are back: the row count from before the collapse"
    );
    assert!(
        matches!(
            &sidebar.items()[4],
            SidebarItemType::Group {
                kind: GroupKind::Labels,
                is_expanded: true
            }
        ),
        "the Labels header is expanded again"
    );
}

/// 'a' on a group header opens the creation dialog for what the group holds;
/// anywhere else the key falls through to the task list.
#[test]
fn a_on_group_headers_creates_project_or_label() {
    let inbox = inbox_project_model();
    let alpha = project_model("Alpha");
    let urgent = label_model("urgent");

    let mut sidebar = SidebarComponent::new();
    sidebar.set_focused(true);
    sidebar.update_data(vec![inbox, alpha], vec![urgent]);

    // From Today: three J presses reach the Labels header.
    for _ in 0..3 {
        sidebar.handle_key_events(shift(KeyCode::Char('J')));
    }
    let on_labels_header = sidebar.handle_key_events(plain(KeyCode::Char('a')));
    assert!(
        matches!(on_labels_header, Action::ShowDialog(DialogType::LabelCreation)),
        "expected the label creation dialog, got {on_labels_header:?}"
    );

    // Two more stops: the urgent label, then the Projects header.
    sidebar.handle_key_events(shift(KeyCode::Char('J'))); // the urgent label
    let on_projects_header = sidebar.handle_key_events(shift(KeyCode::Char('J')));
    assert!(
        matches!(on_projects_header, Action::None),
        "the cursor rests on the Projects header"
    );

    let on_projects_header = sidebar.handle_key_events(plain(KeyCode::Char('a')));
    assert!(
        matches!(on_projects_header, Action::ShowDialog(DialogType::ProjectCreation)),
        "expected the project creation dialog, got {on_projects_header:?}"
    );
}

/// With the cursor on a regular entry, 'a' is not the sidebar's to answer: it
/// returns no action so the task list can start task creation.
#[test]
fn a_on_regular_entry_falls_through() {
    let mut sidebar = SidebarComponent::new();
    sidebar.update_data(
        vec![inbox_project_model(), project_model("Alpha")],
        vec![label_model("urgent")],
    );

    // The cursor starts on the selection (Today).
    let action = sidebar.handle_key_events(plain(KeyCode::Char('a')));
    assert!(
        matches!(action, Action::None),
        "expected the key to fall through, got {action:?}"
    );
}

/// J/K stop on group headers without changing the view: the header names no
/// selection, so the action is empty while the cursor moves.
#[test]
fn j_stops_on_group_headers_without_navigating() {
    let mut sidebar = SidebarComponent::new();
    sidebar.update_data(
        vec![inbox_project_model(), project_model("Alpha")],
        vec![label_model("urgent")],
    );

    // Today -> Tomorrow -> Upcoming navigate; the next stop is the Labels header.
    assert!(matches!(
        sidebar.handle_key_events(shift(KeyCode::Char('J'))),
        Action::NavigateToSidebar(SidebarSelection::Tomorrow)
    ));
    assert!(matches!(
        sidebar.handle_key_events(shift(KeyCode::Char('J'))),
        Action::NavigateToSidebar(SidebarSelection::Upcoming)
    ));
    let on_header = sidebar.handle_key_events(shift(KeyCode::Char('J')));
    assert!(matches!(on_header, Action::None), "no navigation from a group header");
    assert!(
        matches!(
            sidebar.items()[4],
            SidebarItemType::Group {
                kind: GroupKind::Labels,
                ..
            }
        ),
        "the cursor is on the Labels header"
    );

    // K walks back onto Upcoming and navigates again.
    let back = sidebar.handle_key_events(shift(KeyCode::Char('K')));
    assert!(
        matches!(back, Action::NavigateToSidebar(SidebarSelection::Upcoming)),
        "expected to navigate back to Upcoming, got {back:?}"
    );
}
