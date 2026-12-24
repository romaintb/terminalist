use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use terminalist::config::DisplayConfig;
use terminalist::entities::{project, section, task};
use terminalist::theme::Theme;
use terminalist::ui::components::task_list_item_component::{TaskItem, TaskListItemType};
use terminalist::ui::components::TaskListComponent;
use terminalist::ui::core::actions::Action;
use terminalist::ui::core::{Component, SidebarSelection};
use uuid::Uuid;

#[test]
fn test_task_list_component_creation() {
    // Test that TaskListComponent can be created without panicking
    let _task_list = TaskListComponent::new();
}

fn project_model(uuid: Uuid) -> project::Model {
    project::Model {
        uuid,
        backend_uuid: Uuid::nil(),
        remote_id: "p1".to_string(),
        name: "Project".to_string(),
        is_favorite: false,
        is_inbox_project: false,
        order_index: 0,
        parent_uuid: None,
    }
}

fn section_model(uuid: Uuid, project_uuid: Uuid) -> section::Model {
    section::Model {
        uuid,
        backend_uuid: Uuid::nil(),
        remote_id: "s1".to_string(),
        name: "Section".to_string(),
        project_uuid,
        order_index: 0,
    }
}

fn task_model(project_uuid: Uuid, section_uuid: Option<Uuid>, content: &str) -> task::Model {
    task::Model {
        uuid: Uuid::new_v4(),
        backend_uuid: Uuid::nil(),
        remote_id: content.to_string(),
        content: content.to_string(),
        description: None,
        project_uuid,
        section_uuid,
        parent_uuid: None,
        priority: 1,
        order_index: 0,
        due_date: None,
        due_datetime: None,
        is_recurring: false,
        deadline: None,
        duration: None,
        is_completed: false,
        is_deleted: false,
    }
}

fn rendered_task_contents(component: &TaskListComponent) -> Vec<String> {
    component
        .items
        .iter()
        .filter_map(|item| match item {
            TaskListItemType::Task(task_item) => Some(task_item.task.content.clone()),
            _ => None,
        })
        .collect()
}

/// The fully-rendered text of each task row (indent, chevron, status square,
/// content and trailing badges), as the user sees it.
fn rendered_lines(component: &TaskListComponent) -> Vec<String> {
    component
        .items
        .iter()
        .filter_map(|item| match item {
            TaskListItemType::Task(task_item) => Some(
                task_item
                    .line_spans(false, &DisplayConfig::default(), &Theme::default())
                    .iter()
                    .map(|span| span.content.to_string())
                    .collect(),
            ),
            _ => None,
        })
        .collect()
}

/// A task pointing at a section we don't have loaded must still be rendered, not swallowed.
/// Happens on a torn read between the sections query and the tasks query across a sync commit,
/// or when a task's section belongs to another project.
#[test]
fn test_tasks_with_unknown_section_are_still_rendered() {
    let project_uuid = Uuid::new_v4();
    let known_section = Uuid::new_v4();
    let other_project_section = Uuid::new_v4();

    let mut component = TaskListComponent::new();
    component.update_data(
        vec![
            task_model(project_uuid, None, "loose"),
            task_model(project_uuid, Some(known_section), "in known section"),
            task_model(project_uuid, Some(Uuid::new_v4()), "section not loaded"),
            task_model(project_uuid, Some(other_project_section), "section of another project"),
        ],
        vec![
            section_model(known_section, project_uuid),
            section_model(other_project_section, Uuid::new_v4()),
        ],
        vec![project_model(project_uuid)],
        Vec::new(),
        SidebarSelection::Project(project_uuid),
    );

    let mut rendered = rendered_task_contents(&component);
    rendered.sort();
    assert_eq!(
        rendered,
        vec!["in known section", "loose", "section not loaded", "section of another project",]
    );
}

/// A background sync landing mid-navigation rebuilds the list. The cursor is a row number,
/// so a task arriving above it silently slides it onto a different task.
#[test]
fn test_select_task_re_anchors_the_cursor_after_a_reload() {
    let project_uuid = Uuid::new_v4();
    let first = task_model(project_uuid, None, "first");
    let second = task_model(project_uuid, None, "second");
    let second_uuid = second.uuid;
    let projects = vec![project_model(project_uuid)];

    let mut component = TaskListComponent::new();
    component.update_data(
        vec![first.clone(), second.clone()],
        Vec::new(),
        projects.clone(),
        Vec::new(),
        SidebarSelection::Project(project_uuid),
    );
    component.selected_index = 1;
    assert_eq!(component.get_selected_task().map(|task| task.uuid), Some(second_uuid));

    component.update_data(
        vec![task_model(project_uuid, None, "arrived"), first, second],
        Vec::new(),
        projects,
        Vec::new(),
        SidebarSelection::Project(project_uuid),
    );
    assert_eq!(
        component.get_selected_task().map(|task| task.content.as_str()),
        Some("first"),
        "the rebuild alone leaves the cursor on a row number"
    );

    component.select_task(second_uuid);
    assert_eq!(component.get_selected_task().map(|task| task.uuid), Some(second_uuid));
}

fn press(component: &mut TaskListComponent, code: KeyCode) {
    component.handle_key_events(KeyEvent::new(code, KeyModifiers::NONE));
}

fn task_item<'a>(component: &'a TaskListComponent, content: &str) -> &'a TaskItem {
    component
        .items
        .iter()
        .find_map(|item| match item {
            TaskListItemType::Task(task_item) if task_item.task.content == content => Some(task_item),
            _ => None,
        })
        .expect("the task is rendered")
}

/// Subtask lists start collapsed behind a `▸` chevron on the parent's left;
/// `→` reveals one level at a time, `←` hides the subtasks again.
#[test]
fn test_subtasks_collapse_and_expand_with_left_and_right() {
    let project_uuid = Uuid::new_v4();
    let parent = task_model(project_uuid, None, "parent");
    let mut child = task_model(project_uuid, None, "child");
    child.parent_uuid = Some(parent.uuid);
    let mut grandchild = task_model(project_uuid, None, "grandchild");
    grandchild.parent_uuid = Some(child.uuid);

    let mut component = TaskListComponent::new();
    component.update_data(
        vec![parent, child, grandchild],
        Vec::new(),
        vec![project_model(project_uuid)],
        Vec::new(),
        SidebarSelection::Project(project_uuid),
    );

    // Collapsed by default: only the parent row shows, marked by a
    // right-pointing chevron on its left. No subtask count anywhere.
    assert_eq!(rendered_task_contents(&component), vec!["parent"]);
    assert_eq!(task_item(&component, "parent").child_count, 1);
    assert!(!task_item(&component, "parent").expanded);
    assert_eq!(rendered_lines(&component), vec!["▸ ☐ parent #Project"]);

    // Right reveals the child, but the grandchild stays hidden: the parent's
    // chevron flips down, the child (a parent itself) gets its own chevron.
    press(&mut component, KeyCode::Right);
    assert_eq!(rendered_task_contents(&component), vec!["parent", "child"]);
    assert_eq!(
        rendered_lines(&component),
        vec!["▾ ☐ parent #Project", "  ▸ ☐ child #Project"]
    );

    // Right on the child reveals the grandchild: one level per press. The
    // leaf keeps a blank chevron slot, so its square lines up with the rest.
    press(&mut component, KeyCode::Down);
    press(&mut component, KeyCode::Right);
    assert_eq!(
        rendered_task_contents(&component),
        vec!["parent", "child", "grandchild"]
    );
    assert_eq!(
        rendered_lines(&component),
        vec!["▾ ☐ parent #Project", "  ▾ ☐ child #Project", "      ☐ grandchild #Project",]
    );

    // Left on the child hides the grandchild again.
    press(&mut component, KeyCode::Left);
    assert_eq!(rendered_task_contents(&component), vec!["parent", "child"]);
    assert_eq!(
        rendered_lines(&component),
        vec!["▾ ☐ parent #Project", "  ▸ ☐ child #Project"]
    );

    // Left on the parent hides the whole subtask tree.
    press(&mut component, KeyCode::Up);
    press(&mut component, KeyCode::Left);
    assert_eq!(rendered_task_contents(&component), vec!["parent"]);
    assert_eq!(rendered_lines(&component), vec!["▸ ☐ parent #Project"]);
}

/// Click a cell in the task list, as if the component occupied the whole
/// 40x10 area starting at the origin: row 0 is the top border, row 1 the
/// first item, and so on; column 0 is the left border.
fn click(component: &mut TaskListComponent, physical_row: u16, column: u16) {
    let area = Rect::new(0, 0, 40, 10);
    component.handle_mouse(
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: area.x + 1 + column,
            row: area.y + 1 + physical_row,
            modifiers: KeyModifiers::NONE,
        },
        area,
    );
}

/// Clicking a parent task's chevron toggles its subtask list, just like `→`/`←`,
/// and moves the cursor onto the clicked task.
#[test]
fn test_click_on_chevron_toggles_subtasks() {
    let project_uuid = Uuid::new_v4();
    let parent = task_model(project_uuid, None, "parent");
    let mut child = task_model(project_uuid, None, "child");
    child.parent_uuid = Some(parent.uuid);

    let mut component = TaskListComponent::new();
    component.update_data(
        vec![parent, child],
        Vec::new(),
        vec![project_model(project_uuid)],
        Vec::new(),
        SidebarSelection::Project(project_uuid),
    );
    assert_eq!(rendered_task_contents(&component), vec!["parent"]);

    // The parent is the only row (physical index 0); its chevron sits in
    // column 0 at depth 0.
    click(&mut component, 0, 0);
    assert_eq!(rendered_task_contents(&component), vec!["parent", "child"]);
    assert_eq!(
        component.get_selected_task().map(|t| t.content.as_str()),
        Some("parent")
    );

    // Clicking it again collapses the subtask list.
    click(&mut component, 0, 0);
    assert_eq!(rendered_task_contents(&component), vec!["parent"]);
}

/// A click elsewhere on the row only selects the task; the subtask list is
/// left untouched.
#[test]
fn test_click_on_task_content_only_selects() {
    let project_uuid = Uuid::new_v4();
    let parent = task_model(project_uuid, None, "parent");
    let mut child = task_model(project_uuid, None, "child");
    child.parent_uuid = Some(parent.uuid);

    let mut component = TaskListComponent::new();
    component.update_data(
        vec![parent, child],
        Vec::new(),
        vec![project_model(project_uuid)],
        Vec::new(),
        SidebarSelection::Project(project_uuid),
    );

    // Column 4 lands past the chevron (columns 0..2), on the status square.
    click(&mut component, 0, 4);
    assert_eq!(rendered_task_contents(&component), vec!["parent"], "still collapsed");
    assert_eq!(
        component.get_selected_task().map(|t| t.content.as_str()),
        Some("parent")
    );
}

/// A leaf task keeps a blank chevron slot; clicking it does nothing beyond
/// selecting the row.
#[test]
fn test_click_on_leaf_chevron_slot_does_not_panic_or_expand() {
    let project_uuid = Uuid::new_v4();
    let leaf = task_model(project_uuid, None, "leaf");

    let mut component = TaskListComponent::new();
    component.update_data(
        vec![leaf],
        Vec::new(),
        vec![project_model(project_uuid)],
        Vec::new(),
        SidebarSelection::Project(project_uuid),
    );

    click(&mut component, 0, 0);
    assert_eq!(rendered_task_contents(&component), vec!["leaf"]);
    assert_eq!(component.get_selected_task().map(|t| t.content.as_str()), Some("leaf"));
}

/// A nested child's chevron sits one indent width to the right of its
/// parent's; clicking the parent's column on the child's row does nothing,
/// and clicking the child's own column toggles its grandchild.
#[test]
fn test_click_on_nested_chevron_uses_its_own_column() {
    let project_uuid = Uuid::new_v4();
    let parent = task_model(project_uuid, None, "parent");
    let mut child = task_model(project_uuid, None, "child");
    child.parent_uuid = Some(parent.uuid);
    let mut grandchild = task_model(project_uuid, None, "grandchild");
    grandchild.parent_uuid = Some(child.uuid);

    let mut component = TaskListComponent::new();
    component.update_data(
        vec![parent, child, grandchild],
        Vec::new(),
        vec![project_model(project_uuid)],
        Vec::new(),
        SidebarSelection::Project(project_uuid),
    );

    // Reveal the child first (parent is row 0, chevron at column 0).
    click(&mut component, 0, 0);
    assert_eq!(rendered_task_contents(&component), vec!["parent", "child"]);

    // The child is now row 1. Its chevron is shifted to column 2 by its
    // depth-1 indent; clicking column 0 (the parent's own column) misses it.
    click(&mut component, 1, 0);
    assert_eq!(
        rendered_task_contents(&component),
        vec!["parent", "child"],
        "missed the chevron"
    );

    // Clicking the child's actual chevron column reveals the grandchild.
    click(&mut component, 1, 2);
    assert_eq!(
        rendered_task_contents(&component),
        vec!["parent", "child", "grandchild"]
    );
}

/// `y` asks the app layer to copy the selected task to the clipboard; the component
/// itself does not touch the clipboard, it only names the task.
#[test]
fn test_y_requests_copy_of_the_selected_task() {
    let project_uuid = Uuid::new_v4();
    let task = task_model(project_uuid, None, "buy milk");
    let task_uuid = task.uuid;

    let mut component = TaskListComponent::new();
    component.update_data(
        vec![task],
        Vec::new(),
        vec![project_model(project_uuid)],
        Vec::new(),
        SidebarSelection::Project(project_uuid),
    );

    let action = component.handle_key_events(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
    assert!(matches!(action, Action::CopyTaskToClipboard(uuid) if uuid == task_uuid));
}

/// With nothing selected (an empty list), `y` does nothing.
#[test]
fn test_y_without_a_selected_task_does_nothing() {
    let mut component = TaskListComponent::new();
    let action = component.handle_key_events(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));
    assert!(matches!(action, Action::None));
}
