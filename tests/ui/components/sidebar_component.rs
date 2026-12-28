use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{backend::TestBackend, style::Color, Terminal};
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
/// Labels and Projects headers, in that order, with the inbox on top. Both groups
/// start folded; navigating to an entry reveals the group that holds it.
#[test]
fn sidebar_groups_labels_and_projects() {
    let inbox = inbox_project_model();
    let alpha = project_model("Alpha");
    let beta = project_model("Beta");
    let urgent = label_model("urgent");
    let review = label_model("review");

    let mut sidebar = SidebarComponent::new();
    sidebar.update_data(vec![inbox, alpha.clone(), beta.clone()], vec![urgent.clone(), review]);

    // The groups start folded: inbox + 3 views + the two headers.
    let items = sidebar.items();
    assert_eq!(items.len(), 6, "inbox + 3 views + 2 folded group headers");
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
                is_expanded: false
            }
        ),
        "the Labels header starts folded, got {:?}",
        items[4]
    );
    assert!(
        matches!(
            &items[5],
            SidebarItemType::Group {
                kind: GroupKind::Projects,
                is_expanded: false
            }
        ),
        "the Projects header starts folded, got {:?}",
        items[5]
    );

    // Navigating to a label reveals the Labels group around it.
    sidebar.update(Action::NavigateToSidebar(SidebarSelection::Label(urgent.uuid)));
    let items = sidebar.items();
    assert_eq!(
        items.len(),
        8,
        "inbox + 3 views + Labels header + 2 labels + the folded Projects header"
    );
    assert!(
        matches!(
            &items[4],
            SidebarItemType::Group {
                kind: GroupKind::Labels,
                is_expanded: true
            }
        ),
        "the Labels header is expanded, got {:?}",
        items[4]
    );
    assert!(matches!(&items[5], SidebarItemType::Label { label } if label.uuid == urgent.uuid));
    assert!(matches!(&items[6], SidebarItemType::Label { label, .. } if label.name == "review"));

    // Navigating to a project reveals the Projects group around it.
    sidebar.update(Action::NavigateToSidebar(SidebarSelection::Project(alpha.uuid)));
    let items = sidebar.items();
    assert_eq!(
        items.len(),
        10,
        "inbox + 3 views + Labels header + 2 labels + Projects header + 2 projects"
    );
    assert!(
        matches!(
            &items[7],
            SidebarItemType::Group {
                kind: GroupKind::Projects,
                is_expanded: true
            }
        ),
        "the Projects header is expanded, got {:?}",
        items[7]
    );
    assert!(matches!(&items[8], SidebarItemType::Project { project, .. } if project.uuid == alpha.uuid));
    assert!(matches!(&items[9], SidebarItemType::Project { project, .. } if project.name == "Beta"));
}

/// H collapses the group under the cursor and L expands it again; the cursor
/// stays on the header while its rows disappear and come back. A data refresh
/// respects the fold: the cursor resting on a header means the user folded it,
/// even when the selection is hidden inside.
#[test]
fn groups_collapse_with_h_and_l() {
    let inbox = inbox_project_model();
    let alpha = project_model("Alpha");
    let urgent = label_model("urgent");

    let mut sidebar = SidebarComponent::new();
    sidebar.update_data(vec![inbox, alpha], vec![urgent.clone()]);

    // The groups start folded; navigating to the label reveals its group.
    sidebar.update(Action::NavigateToSidebar(SidebarSelection::Label(urgent.uuid)));
    assert_eq!(
        sidebar.items().len(),
        7,
        "inbox + 3 views + Labels header + 1 label + the folded Projects header"
    );

    // Walk the cursor back onto the Labels header.
    let onto_header = sidebar.handle_key_events(shift(KeyCode::Char('K')));
    assert!(
        matches!(onto_header, Action::None),
        "the cursor rests on the header without navigating"
    );

    // H folds the group under the cursor; the label disappears, the cursor stays.
    sidebar.handle_key_events(plain(KeyCode::Char('H')));
    let items = sidebar.items();
    assert_eq!(
        items.len(),
        6,
        "the label is hidden: inbox + 3 views + 2 folded headers"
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

    // A refresh must not re-expand the group the user just folded, even though
    // the selection (the urgent label) is hidden inside it: the cursor rests
    // on the header, which means the fold is deliberate.
    sidebar.update_data(vec![inbox_project_model(), project_model("Alpha")], vec![urgent]);
    assert_eq!(sidebar.items().len(), 6, "the refresh keeps the Labels group folded");

    // L expands it again; the label comes back under the cursor.
    sidebar.handle_key_events(plain(KeyCode::Char('L')));
    assert_eq!(
        sidebar.items().len(),
        7,
        "the label is back: the row count from before the fold"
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

/// 'A' on a group header opens the creation dialog for what the group holds;
/// anywhere else the key does nothing.
#[test]
fn capital_a_on_group_headers_creates_project_or_label() {
    let inbox = inbox_project_model();
    let alpha = project_model("Alpha");
    let urgent = label_model("urgent");

    let mut sidebar = SidebarComponent::new();
    sidebar.set_focused(true);
    sidebar.update_data(vec![inbox, alpha], vec![urgent]);

    // From Today: three J presses reach the Labels header. The labels stay
    // hidden — the group is folded — so the header is the stop after Upcoming.
    for _ in 0..3 {
        sidebar.handle_key_events(shift(KeyCode::Char('J')));
    }
    let on_labels_header = sidebar.handle_key_events(plain(KeyCode::Char('A')));
    assert!(
        matches!(on_labels_header, Action::ShowDialog(DialogType::LabelCreation)),
        "expected the label creation dialog, got {on_labels_header:?}"
    );

    // The labels are folded away, so the very next stop is the Projects header.
    let on_projects_header = sidebar.handle_key_events(shift(KeyCode::Char('J')));
    assert!(
        matches!(on_projects_header, Action::None),
        "the cursor rests on the Projects header"
    );

    let on_projects_header = sidebar.handle_key_events(plain(KeyCode::Char('A')));
    assert!(
        matches!(on_projects_header, Action::ShowDialog(DialogType::ProjectCreation)),
        "expected the project creation dialog, got {on_projects_header:?}"
    );
}

/// 'a' never gets an answer from the sidebar — not on regular entries, not on
/// group headers: it always falls through to the task list, where it starts
/// task creation.
#[test]
fn a_falls_through_everywhere_in_the_sidebar() {
    let mut sidebar = SidebarComponent::new();
    sidebar.update_data(
        vec![inbox_project_model(), project_model("Alpha")],
        vec![label_model("urgent")],
    );

    // The cursor starts on the selection (Today).
    let on_today = sidebar.handle_key_events(plain(KeyCode::Char('a')));
    assert!(
        matches!(on_today, Action::None),
        "expected the key to fall through, got {on_today:?}"
    );

    // Walk the cursor onto the Labels header: 'a' falls through there too.
    for _ in 0..3 {
        sidebar.handle_key_events(shift(KeyCode::Char('J')));
    }
    let on_header = sidebar.handle_key_events(plain(KeyCode::Char('a')));
    assert!(
        matches!(on_header, Action::None),
        "expected the key to fall through on a group header, got {on_header:?}"
    );
}

/// 'A' off the group headers always creates a project: it's a legacy key that
/// acts on the sidebar without needing focus, and views/labels have nothing
/// else for it to create.
#[test]
fn capital_a_elsewhere_creates_a_project() {
    let alpha = project_model("Alpha");

    let mut sidebar = SidebarComponent::new();
    sidebar.update_data(vec![inbox_project_model(), alpha.clone()], vec![label_model("urgent")]);

    // The cursor starts on the selection (Today).
    let on_today = sidebar.handle_key_events(plain(KeyCode::Char('A')));
    assert!(
        matches!(on_today, Action::ShowDialog(DialogType::ProjectCreation)),
        "expected project creation off the group headers, got {on_today:?}"
    );

    // Navigate to a project: the group reveals and the cursor anchors on a
    // regular project row.
    sidebar.update(Action::NavigateToSidebar(SidebarSelection::Project(alpha.uuid)));
    let on_project = sidebar.handle_key_events(plain(KeyCode::Char('A')));
    assert!(
        matches!(on_project, Action::ShowDialog(DialogType::ProjectCreation)),
        "expected project creation on a project row, got {on_project:?}"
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

/// The plain arrows (and j/k) stop on group headers exactly like J/K: the
/// header names no view, so the action is empty while the cursor moves there.
#[test]
fn arrows_stop_on_group_headers_like_j_and_k() {
    let mut sidebar = SidebarComponent::new();
    sidebar.set_focused(true);
    sidebar.update_data(
        vec![inbox_project_model(), project_model("Alpha")],
        vec![label_model("urgent")],
    );

    // Today -> Tomorrow -> Upcoming navigate; the next stop is the Labels header.
    assert!(matches!(
        sidebar.handle_key_events(plain(KeyCode::Down)),
        Action::NavigateToSidebar(SidebarSelection::Tomorrow)
    ));
    assert!(matches!(
        sidebar.handle_key_events(plain(KeyCode::Down)),
        Action::NavigateToSidebar(SidebarSelection::Upcoming)
    ));
    let on_header = sidebar.handle_key_events(plain(KeyCode::Down));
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

    // Up walks back onto Upcoming and navigates again.
    let back = sidebar.handle_key_events(plain(KeyCode::Up));
    assert!(
        matches!(back, Action::NavigateToSidebar(SidebarSelection::Upcoming)),
        "expected to navigate back to Upcoming, got {back:?}"
    );
}

/// Left/Right fold and unfold the group (or folder) under the cursor, just
/// like H/L, but only while the sidebar has focus: elsewhere they belong to
/// the task list, which uses them to collapse/expand subtasks.
#[test]
fn arrows_fold_and_unfold_the_group_under_the_cursor() {
    let inbox = inbox_project_model();
    let alpha = project_model("Alpha");
    let urgent = label_model("urgent");

    let mut sidebar = SidebarComponent::new();
    sidebar.set_focused(true);
    sidebar.update_data(vec![inbox, alpha], vec![urgent.clone()]);

    // The groups start folded; navigating to the label reveals its group.
    sidebar.update(Action::NavigateToSidebar(SidebarSelection::Label(urgent.uuid)));
    assert_eq!(
        sidebar.items().len(),
        7,
        "inbox + 3 views + Labels header + 1 label + the folded Projects header"
    );

    // Walk the cursor back onto the Labels header.
    sidebar.handle_key_events(plain(KeyCode::Up));

    // Left folds the group under the cursor; the label disappears.
    sidebar.handle_key_events(plain(KeyCode::Left));
    assert_eq!(
        sidebar.items().len(),
        6,
        "the label is hidden: inbox + 3 views + 2 folded headers"
    );

    // Right expands it again.
    sidebar.handle_key_events(plain(KeyCode::Right));
    assert_eq!(sidebar.items().len(), 7, "the label is back once the group is expanded");
}

/// Without focus, Left/Right do nothing on the sidebar (unlike H/L, which are
/// legacy keys): the event cascade is left to fall through to the task list.
#[test]
fn arrows_need_focus_unlike_h_and_l() {
    let inbox = inbox_project_model();
    let alpha = project_model("Alpha");
    let urgent = label_model("urgent");

    let mut sidebar = SidebarComponent::new();
    sidebar.set_focused(false);
    sidebar.update_data(vec![inbox, alpha], vec![urgent.clone()]);
    sidebar.update(Action::NavigateToSidebar(SidebarSelection::Label(urgent.uuid)));
    sidebar.handle_key_events(shift(KeyCode::Char('K'))); // onto the Labels header

    let before = sidebar.items().len();
    assert!(matches!(sidebar.handle_key_events(plain(KeyCode::Left)), Action::None));
    assert_eq!(
        sidebar.items().len(),
        before,
        "Left without focus must not fold the group"
    );
}

/// A data sync reveals the group that hides the active selection: a fresh start
/// with a default project opens that project's group so the cursor can anchor
/// on the project's row.
#[test]
fn update_data_reveals_the_group_hiding_the_selection() {
    let alpha = project_model("Alpha");

    let mut sidebar = SidebarComponent::new();
    sidebar.selection = SidebarSelection::Project(alpha.uuid);
    sidebar.update_data(vec![alpha.clone()], Vec::new());

    // No inbox: Today, Tomorrow, Upcoming, the Labels header, then the
    // Projects header, expanded to reveal the selected project.
    let items = sidebar.items();
    assert_eq!(
        items.len(),
        6,
        "3 views + the folded Labels header + the Projects header + Alpha"
    );
    assert!(
        matches!(
            &items[4],
            SidebarItemType::Group {
                kind: GroupKind::Projects,
                is_expanded: true
            }
        ),
        "the Projects group is revealed, got {:?}",
        items[4]
    );
    assert!(matches!(&items[5], SidebarItemType::Project { project, .. } if project.uuid == alpha.uuid));

    // The cursor anchored on Alpha: the stop after it wraps around to Today.
    // Had it anchored on the header instead, the next stop would be Alpha.
    let down = sidebar.handle_key_events(shift(KeyCode::Char('J')));
    assert!(
        matches!(down, Action::NavigateToSidebar(SidebarSelection::Today)),
        "expected the cursor on Alpha with the next stop wrapping to Today, got {down:?}"
    );
}

/// Only the row under the cursor is highlighted. With the cursor resting on
/// a group header, the active view's row above must not stay highlighted too.
#[test]
fn only_the_row_under_the_cursor_is_highlighted() {
    let mut sidebar = SidebarComponent::new();
    sidebar.update_data(
        vec![inbox_project_model(), project_model("Alpha")],
        vec![label_model("urgent")],
    );

    // Walk the cursor onto the Labels header. The first two stops navigate
    // (selection: Upcoming); the third only moves the cursor.
    for _ in 0..3 {
        sidebar.handle_key_events(shift(KeyCode::Char('J')));
    }

    let backend = TestBackend::new(40, 20);
    let mut terminal = Terminal::new(backend).unwrap();
    let frame = terminal
        .draw(|f| {
            let area = f.area();
            sidebar.render(f, area);
        })
        .unwrap();

    // Rows: inbox, Today, Tomorrow, Upcoming, Labels header — the header is
    // the fifth row inside the border, Upcoming the fourth. Names start in
    // column 5 (border, fold slot, icon, space).
    let header_row = 5;
    let upcoming_row = 4;
    assert_eq!(
        frame.buffer[(5, header_row)].fg,
        Color::Yellow,
        "the group header under the cursor is highlighted"
    );
    assert_eq!(
        frame.buffer[(5, upcoming_row)].fg,
        Color::White,
        "the active view's row is not highlighted while the cursor rests elsewhere"
    );
}

/// Every row renders [indent][fold slot][icon][space]name: the indent shows
/// the hierarchy — group headers at the top, their labels and projects one
/// level in, subprojects one more — and the icon never touches the name.
#[test]
fn rows_align_names_in_one_column() {
    let inbox = inbox_project_model();
    let big = project_model("Big");
    let child = project::Model {
        parent_uuid: Some(big.uuid),
        ..project_model("Child")
    };
    let urgent = label_model("urgent");

    let mut sidebar = SidebarComponent::new();
    sidebar.update_data(vec![inbox, big.clone(), child], vec![urgent.clone()]);
    // Reveal both groups so rows of every type render.
    sidebar.update(Action::NavigateToSidebar(SidebarSelection::Label(urgent.uuid)));
    sidebar.update(Action::NavigateToSidebar(SidebarSelection::Project(big.uuid)));

    let backend = TestBackend::new(40, 20);
    let mut terminal = Terminal::new(backend).unwrap();
    let frame = terminal
        .draw(|f| {
            let area = f.area();
            sidebar.render(f, area);
        })
        .unwrap();

    // Rows render inside the block border, one per item below the top border.
    // Before every name: the border, the fold slot, the icon and a single
    // space — four columns — plus two columns of indent per hierarchy level.
    // The group headers sit at the top of the hierarchy, their labels and
    // projects one level in, subprojects one more.
    for (index, item) in sidebar.items().iter().enumerate() {
        let row = 1 + index as u16;
        let (name, depth) = match item {
            SidebarItemType::SpecialView { name, .. } => (name.clone(), 0),
            SidebarItemType::Group { kind, .. } => (
                match kind {
                    GroupKind::Labels => "Labels",
                    GroupKind::Projects => "Projects",
                }
                .to_string(),
                0,
            ),
            // The inbox renders outside the groups, at the top like them.
            SidebarItemType::Project { project, depth, .. } if project.is_inbox_project => (project.name.clone(), 0),
            SidebarItemType::Project { project, depth, .. } => (project.name.clone(), *depth),
            SidebarItemType::Label { label } => (label.name.clone(), 1),
        };
        let name_col = 1 + 4 + 2 * depth as u16;

        // Exactly one space between the icon and the name, and an icon there.
        assert_eq!(
            frame.buffer[(name_col - 1, row)].symbol(),
            " ",
            "one space before the name {name:?} on row {row}"
        );
        assert_ne!(
            frame.buffer[(name_col - 2, row)].symbol(),
            " ",
            "an icon sits before the space before {name:?} on row {row}"
        );

        // The name itself starts in the shared column.
        let mut rendered = String::new();
        for x in name_col..name_col + name.chars().count() as u16 {
            rendered.push_str(frame.buffer[(x, row)].symbol());
        }
        assert_eq!(rendered, name, "the name starts in column {name_col} on row {row}");
    }
}
