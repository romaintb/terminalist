use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{backend::TestBackend, Terminal};
use terminalist::entities::project;
use terminalist::ui::components::DialogComponent;
use terminalist::ui::core::{
    actions::{Action, DialogType},
    Component,
};
use uuid::Uuid;

fn project_model(uuid: Uuid, name: &str, is_inbox_project: bool) -> project::Model {
    project::Model {
        uuid,
        backend_uuid: Uuid::nil(),
        remote_id: name.to_string(),
        name: name.to_string(),
        is_favorite: false,
        is_inbox_project,
        order_index: 0,
        parent_uuid: None,
    }
}

fn press(dialog: &mut DialogComponent, code: KeyCode) -> Action {
    dialog.handle_key_events(KeyEvent::new(code, KeyModifiers::NONE))
}

/// Opens an edit dialog on a task living in `projects[0]`.
fn editing_dialog(projects: &[project::Model], task_uuid: Uuid) -> DialogComponent {
    let mut dialog = DialogComponent::new();
    dialog.update_data_with_tasks(projects.to_vec(), Vec::new(), Vec::new());
    dialog.update(Action::ShowDialog(DialogType::TaskEdit {
        task_uuid,
        content: "Buy milk".to_string(),
        project_uuid: projects[0].uuid,
    }));
    dialog
}

/// Tab must cycle the edit dialog through every project, inbox included, and wrap around.
#[test]
fn test_task_edit_tab_cycles_projects() {
    let inbox = project_model(Uuid::new_v4(), "Inbox", true);
    let work = project_model(Uuid::new_v4(), "Work", false);
    let home = project_model(Uuid::new_v4(), "Home", false);
    let projects = vec![inbox.clone(), work.clone(), home.clone()];

    let mut dialog = editing_dialog(&projects, Uuid::new_v4());
    assert_eq!(dialog.selected_task_project_uuid, Some(inbox.uuid));

    press(&mut dialog, KeyCode::Tab);
    assert_eq!(dialog.selected_task_project_uuid, Some(work.uuid));

    press(&mut dialog, KeyCode::Tab);
    assert_eq!(dialog.selected_task_project_uuid, Some(home.uuid));

    press(&mut dialog, KeyCode::Tab);
    assert_eq!(dialog.selected_task_project_uuid, Some(inbox.uuid));
}

/// Saving after Tab asks for the move; saving without Tab does not.
#[test]
fn test_task_edit_submits_move_only_when_project_changed() {
    let inbox = project_model(Uuid::new_v4(), "Inbox", true);
    let work = project_model(Uuid::new_v4(), "Work", false);
    let projects = vec![inbox.clone(), work.clone()];
    let task_uuid = Uuid::new_v4();

    let mut untouched = editing_dialog(&projects, task_uuid);
    match press(&mut untouched, KeyCode::Enter) {
        Action::EditTask { move_to_project, .. } => assert_eq!(move_to_project, None),
        other => panic!("expected EditTask, got {other:?}"),
    }

    let mut moved = editing_dialog(&projects, task_uuid);
    press(&mut moved, KeyCode::Tab);
    match press(&mut moved, KeyCode::Enter) {
        Action::EditTask { move_to_project, .. } => assert_eq!(move_to_project, Some(work.uuid)),
        other => panic!("expected EditTask, got {other:?}"),
    }
}

/// 'y' on an error dialog asks the app layer to copy its message, instead of the usual
/// any-key-dismisses behavior.
#[test]
fn test_error_dialog_y_requests_copy_of_the_message() {
    let mut dialog = DialogComponent::new();
    dialog.update(Action::ShowDialog(DialogType::Error("boom".to_string())));

    let action = press(&mut dialog, KeyCode::Char('y'));
    assert!(matches!(action, Action::CopyDialogMessageToClipboard(message) if message == "boom"));
}

/// Info and error dialogs share the same key handling, so 'y' copies there too.
#[test]
fn test_info_dialog_y_requests_copy_of_the_message() {
    let mut dialog = DialogComponent::new();
    dialog.update(Action::ShowDialog(DialogType::Info("fyi".to_string())));

    let action = press(&mut dialog, KeyCode::Char('y'));
    assert!(matches!(action, Action::CopyDialogMessageToClipboard(message) if message == "fyi"));
}

/// Scroll keys still scroll an error dialog instead of being swallowed by the copy key.
#[test]
fn test_error_dialog_scroll_keys_still_scroll() {
    let mut dialog = DialogComponent::new();
    dialog.update(Action::ShowDialog(DialogType::Error("boom".to_string())));

    assert!(matches!(press(&mut dialog, KeyCode::Down), Action::None));
    assert!(matches!(press(&mut dialog, KeyCode::Char('j')), Action::None));
}

/// Any other key still dismisses the error dialog, same as before the copy key was added.
#[test]
fn test_error_dialog_other_key_still_dismisses() {
    let mut dialog = DialogComponent::new();
    dialog.update(Action::ShowDialog(DialogType::Error("boom".to_string())));

    assert!(matches!(press(&mut dialog, KeyCode::Char('x')), Action::HideDialog));
}

/// Any other key still dismisses the info dialog, same as the error dialog.
#[test]
fn test_info_dialog_other_key_still_dismisses() {
    let mut dialog = DialogComponent::new();
    dialog.update(Action::ShowDialog(DialogType::Info("fyi".to_string())));

    assert!(matches!(press(&mut dialog, KeyCode::Char('x')), Action::HideDialog));
}

/// Renders `dialog` on an 80x24 terminal and returns its lines, trailing spaces trimmed.
fn rendered_lines(dialog: &mut DialogComponent) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    let frame = terminal.draw(|f| dialog.render(f, f.area())).unwrap();
    (0..frame.buffer.area.height)
        .map(|row| {
            (0..frame.buffer.area.width)
                .map(|col| frame.buffer[(col, row)].symbol())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

/// The copy key has to be legible to be usable, and the dialog box is narrower than the
/// terminal: the whole hint, not a prefix of it, must survive at 80 columns.
#[test]
fn test_info_and_error_dialogs_show_the_whole_copy_hint() {
    for dialog_type in [DialogType::Info("fyi".to_string()), DialogType::Error("boom".to_string())] {
        let mut dialog = DialogComponent::new();
        dialog.update(Action::ShowDialog(dialog_type.clone()));

        let lines = rendered_lines(&mut dialog);
        let hint = lines
            .iter()
            .find(|line| line.contains("'y'"))
            .unwrap_or_else(|| panic!("{dialog_type:?} renders a hint naming the copy key"));

        // The hint sits inside the box, so the rendered row carries the borders too.
        for part in ["'y' copy", "j/k scroll", "any key closes"] {
            assert!(
                hint.contains(part),
                "{dialog_type:?} hint keeps {part:?} instead of truncating it, got {hint:?}"
            );
        }
    }
}
