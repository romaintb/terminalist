//! Panel focus routing, driven through AppComponent's real event loop.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use std::path::PathBuf;
use std::sync::Arc;
use terminalist::config::Config;
use terminalist::entities::backend;
use terminalist::storage::LocalStorage;
use terminalist::sync::SyncService;
use terminalist::ui::app_component::AppComponent;
use terminalist::ui::core::actions::DialogType;
use terminalist::ui::core::{EventType, Focus, SidebarSelection};
use tokio::sync::Mutex;
use uuid::Uuid;

/// An app wired to a private throwaway database, mirroring the startup test.
/// The backend never answers, which is fine: these tests never await a sync.
async fn test_app() -> (AppComponent, Arc<Mutex<LocalStorage>>, PathBuf) {
    use sea_orm::{EntityTrait, Set};

    let db_path = std::env::temp_dir().join(format!("terminalist-focus-{}.db", Uuid::new_v4()));
    let storage = LocalStorage::new_at(db_path.clone()).await.unwrap();
    let backend_uuid = Uuid::new_v4();

    backend::Entity::insert(backend::ActiveModel {
        uuid: Set(backend_uuid),
        backend_type: Set("test".to_string()),
        name: Set("Unavailable backend".to_string()),
        credentials: Set("{}".to_string()),
    })
    .exec(&storage.conn)
    .await
    .unwrap();

    let storage = Arc::new(Mutex::new(storage));
    let sync_service = SyncService::new_for_test(storage.clone(), backend_uuid);
    let app = AppComponent::new(sync_service, Config::default(), Vec::new());
    (app, storage, db_path)
}

async fn cleanup(app: AppComponent, storage: Arc<Mutex<LocalStorage>>, db_path: PathBuf) {
    drop(app); // TaskManager cancels its tasks on drop
    storage.lock().await.conn.clone().close().await.unwrap();
    let _ = std::fs::remove_file(db_path);
}

fn key(code: KeyCode) -> EventType {
    EventType::Key(KeyEvent::new(code, KeyModifiers::NONE))
}

fn tab() -> EventType {
    key(KeyCode::Tab)
}

fn click(column: u16, row: u16) -> EventType {
    EventType::Mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
}

#[tokio::test]
async fn focus_starts_on_the_task_list() {
    let (app, storage, db_path) = test_app().await;
    assert_eq!(
        app.focus(),
        Focus::TaskList,
        "a fresh start puts the keyboard on the task list"
    );
    cleanup(app, storage, db_path).await;
}

#[tokio::test]
async fn tab_toggles_focus_back_and_forth() {
    let (mut app, storage, db_path) = test_app().await;

    app.handle_event(tab()).await.unwrap();
    assert_eq!(app.focus(), Focus::Sidebar);

    app.handle_event(tab()).await.unwrap();
    assert_eq!(app.focus(), Focus::TaskList);

    // Shift+Tab runs the cycle in reverse too.
    app.handle_event(key(KeyCode::BackTab)).await.unwrap();
    assert_eq!(app.focus(), Focus::Sidebar);

    cleanup(app, storage, db_path).await;
}

#[tokio::test]
async fn hiding_the_sidebar_pulls_focus_back_and_tab_becomes_a_no_op() {
    let (mut app, storage, db_path) = test_app().await;

    // Focus the sidebar first, then hide it with 'b'.
    app.handle_event(tab()).await.unwrap();
    assert_eq!(app.focus(), Focus::Sidebar);
    app.handle_event(key(KeyCode::Char('b'))).await.unwrap();
    assert_eq!(
        app.focus(),
        Focus::TaskList,
        "hiding the sidebar must pull the focus back to the task list"
    );

    // With the sidebar hidden, Tab has nothing to toggle.
    app.handle_event(tab()).await.unwrap();
    assert_eq!(app.focus(), Focus::TaskList);

    // Bringing the sidebar back does not restore the old focus either.
    app.handle_event(key(KeyCode::Char('b'))).await.unwrap();
    assert_eq!(app.focus(), Focus::TaskList);
    app.handle_event(tab()).await.unwrap();
    assert_eq!(app.focus(), Focus::Sidebar, "with the sidebar back, Tab works again");

    cleanup(app, storage, db_path).await;
}

#[tokio::test]
async fn tab_does_not_flip_focus_while_a_dialog_is_open() {
    let (mut app, storage, db_path) = test_app().await;

    // Focus the sidebar, then open the help dialog on top.
    app.handle_event(tab()).await.unwrap();
    assert_eq!(app.focus(), Focus::Sidebar);
    app.handle_event(key(KeyCode::Char('?'))).await.unwrap();
    assert!(matches!(app.open_dialog(), Some(DialogType::Help)));

    // The dialog takes every key: Tab must not flip the focus underneath it.
    app.handle_event(tab()).await.unwrap();
    assert_eq!(app.focus(), Focus::Sidebar);

    // Closing the dialog restores normal routing.
    app.handle_event(key(KeyCode::Char('?'))).await.unwrap();
    assert!(app.open_dialog().is_none());
    app.handle_event(tab()).await.unwrap();
    assert_eq!(app.focus(), Focus::TaskList);

    cleanup(app, storage, db_path).await;
}

#[tokio::test]
async fn a_click_focuses_the_panel_it_lands_in() {
    let (mut app, storage, db_path) = test_app().await;
    // The sidebar occupies the first 30 columns by default.

    app.handle_event(click(2, 3)).await.unwrap();
    assert_eq!(app.focus(), Focus::Sidebar, "a click in the sidebar focuses it");

    app.handle_event(click(40, 3)).await.unwrap();
    assert_eq!(app.focus(), Focus::TaskList, "a click in the task list focuses it");

    // The scroll wheel scrolls but does not steal the focus.
    app.handle_event(click(2, 3)).await.unwrap();
    assert_eq!(app.focus(), Focus::Sidebar);
    app.handle_event(EventType::Mouse(MouseEvent {
        kind: MouseEventKind::ScrollUp,
        column: 40,
        row: 3,
        modifiers: KeyModifiers::NONE,
    }))
    .await
    .unwrap();
    assert_eq!(app.focus(), Focus::Sidebar, "scrolling must not move the focus");

    cleanup(app, storage, db_path).await;
}

#[tokio::test]
async fn legacy_uppercase_sidebar_keys_do_not_move_focus() {
    let (mut app, storage, db_path) = test_app().await;
    assert_eq!(app.focus(), Focus::TaskList);
    // A tick syncs the initial (empty) data into the sidebar items.
    app.handle_event(EventType::Tick).await.unwrap();

    // J/K navigate the sidebar while focus stays on the task list.
    app.handle_event(key(KeyCode::Char('J'))).await.unwrap();
    assert_eq!(app.state.sidebar_selection, SidebarSelection::Tomorrow);
    assert_eq!(app.focus(), Focus::TaskList);
    app.handle_event(key(KeyCode::Char('K'))).await.unwrap();
    assert_eq!(app.state.sidebar_selection, SidebarSelection::Today);
    assert_eq!(app.focus(), Focus::TaskList);

    // Uppercase A opens project creation without stealing focus.
    app.handle_event(key(KeyCode::Char('A'))).await.unwrap();
    assert!(matches!(app.open_dialog(), Some(DialogType::ProjectCreation)));
    assert_eq!(app.focus(), Focus::TaskList);

    cleanup(app, storage, db_path).await;
}

#[tokio::test]
async fn a_routes_by_focus() {
    let (mut app, storage, db_path) = test_app().await;

    // Focus on the task list: 'a' creates a task.
    app.handle_event(key(KeyCode::Char('a'))).await.unwrap();
    assert!(
        matches!(app.open_dialog(), Some(DialogType::TaskCreation { .. })),
        "'a' with the task list focused should open task creation"
    );
    app.handle_event(key(KeyCode::Esc)).await.unwrap();
    assert!(app.open_dialog().is_none());

    // Focus on the sidebar: 'a' creates a project.
    app.handle_event(tab()).await.unwrap();
    app.handle_event(key(KeyCode::Char('a'))).await.unwrap();
    assert!(
        matches!(app.open_dialog(), Some(DialogType::ProjectCreation)),
        "'a' with the sidebar focused should open project creation"
    );

    cleanup(app, storage, db_path).await;
}
