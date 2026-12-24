//! Task list component for displaying and managing tasks in the UI.
//!
//! This component provides the main interface for viewing and interacting with tasks.
//! It supports multiple view modes (Today, Tomorrow, Upcoming, Projects, Labels) and
//! handles task selection, keyboard navigation, and user interactions.

use std::collections::{HashMap, HashSet};

use crate::config::DisplayConfig;
use crate::constants::{HEADER_OVERDUE, HEADER_TODAY, HEADER_TOMORROW, UI_NO_TASK_SELECTED_DUE_DATE};
use crate::entities::{label, project, section, task};
use crate::theme::Theme;
use crate::ui::components::scrollbar_helper::ScrollbarHelper;
use crate::ui::components::task_list_item_component::{ListItem, TaskItem, TaskListItemType};
use crate::ui::core::operations::Due;
use crate::ui::core::SidebarSelection;
use crate::ui::core::{
    actions::{Action, DialogType},
    Component,
};
use crate::utils::datetime;
use chrono::{Duration, Local};
use crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use log::info;
use ratatui::{
    layout::Rect,
    style::{Modifier, Style},
    widgets::{Block, BorderType, Borders, List, ListItem as RatatuiListItem, ListState},
    Frame,
};
use uuid::Uuid;

/// Main task list component that displays tasks in various view modes.
///
/// This component handles:
/// - Task display with proper formatting and icons
/// - Keyboard navigation and selection
/// - Context-sensitive headers and grouping
/// - Integration with different view modes (Today, Projects, Labels, etc.)
/// - Task interaction events (complete, edit, delete)
///
/// The component automatically groups tasks based on the current view mode and
/// provides appropriate headers and visual indicators.
pub struct TaskListComponent {
    pub items: Vec<TaskListItemType>,
    pub selected_index: usize,
    pub list_state: ListState,
    pub sidebar_selection: SidebarSelection,
    pub sections: Vec<section::Model>,
    pub projects: Vec<project::Model>,
    pub labels: Vec<label::Model>,
    // Keep raw task data for building items
    pub tasks: Vec<task::Model>,
    pub display_config: DisplayConfig,
    scrollbar_helper: ScrollbarHelper,
    /// Height of the scrollable task area in rows, refreshed on every render.
    /// The paging keys use it to scroll by exactly one viewport.
    viewport_height: usize,
    /// Whether the task list currently owns the keyboard. Synced from
    /// `AppComponent` on every event; the focused panel draws an accent border.
    /// Defaults to `true` so the task list owns the keyboard on startup.
    focused: bool,
    /// Subtask lists the user expanded, per view. A view or task missing from
    /// the map is collapsed; entries survive reloads and view switches, like
    /// Todoist's per-device memory of expanded subtask lists.
    expanded_tasks: HashMap<SidebarSelection, HashSet<Uuid>>,
    theme: Theme,
}

impl Default for TaskListComponent {
    fn default() -> Self {
        Self::new()
    }
}

impl TaskListComponent {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            tasks: Vec::new(),
            selected_index: 0,
            list_state: ListState::default(),
            sidebar_selection: SidebarSelection::Today,
            sections: Vec::new(),
            projects: Vec::new(),
            labels: Vec::new(),
            display_config: DisplayConfig::default(),
            scrollbar_helper: ScrollbarHelper::new(),
            viewport_height: 0,
            focused: true,
            expanded_tasks: HashMap::new(),
            theme: Theme::default(),
        }
    }

    /// Whether the task list currently owns the keyboard.
    pub fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    pub fn update_display_config(&mut self, display_config: DisplayConfig) {
        self.display_config = display_config;
    }

    pub fn update_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    pub fn update_data(
        &mut self,
        tasks: Vec<task::Model>,
        sections: Vec<section::Model>,
        projects: Vec<project::Model>,
        labels: Vec<label::Model>,
        sidebar_selection: SidebarSelection,
    ) {
        self.tasks = tasks;
        self.sections = sections;
        self.projects = projects;
        self.labels = labels;
        self.sidebar_selection = sidebar_selection;

        // Build the flat list of items from the hierarchical task data
        self.build_item_list();
        self.update_list_state();
    }

    /// Build the flat list of items from task data
    fn build_item_list(&mut self) {
        self.items.clear();

        if self.tasks.is_empty() {
            return;
        }

        // Handle different sidebar selections with appropriate sectioning
        match &self.sidebar_selection {
            SidebarSelection::Today => self.build_today_items(),
            SidebarSelection::Tomorrow => self.build_tomorrow_items(),
            SidebarSelection::Upcoming => self.build_upcoming_items(),
            SidebarSelection::Project(uuid) => {
                let uuid = *uuid;
                self.build_project_items(&uuid);
            }
            SidebarSelection::Label(uuid) => {
                let uuid = *uuid;
                self.build_label_items(&uuid);
            }
        }
    }

    /// Build items for Today view (with Overdue and Today sections)
    fn build_today_items(&mut self) {
        use crate::ui::components::task_list_item_component::{HeaderItem, SeparatorItem};

        let now = chrono::Local::now().date_naive();
        let mut overdue_tasks = Vec::new();
        let mut today_tasks = Vec::new();

        // Separate tasks by date (only root tasks - subtasks will be added recursively)
        for task in self.tasks.iter().filter(|t| t.parent_uuid.is_none()) {
            if let Some(due_date_str) = &task.due_date {
                if let Ok(due_date) = datetime::parse_date(due_date_str) {
                    if due_date < now {
                        overdue_tasks.push(task.clone());
                    } else if due_date == now {
                        today_tasks.push(task.clone());
                    }
                }
            }
        }

        // Add overdue section if there are overdue tasks
        if !overdue_tasks.is_empty() {
            self.items
                .push(TaskListItemType::Header(HeaderItem::new(HEADER_OVERDUE.to_string(), 0)));

            for task in overdue_tasks {
                self.add_task_and_children_to_items(task, 0);
            }

            // Add separator between sections if we have both
            if !today_tasks.is_empty() {
                self.items.push(TaskListItemType::Separator(SeparatorItem::new(0)));
            }
        }

        // Add today section if there are today tasks
        if !today_tasks.is_empty() {
            self.items
                .push(TaskListItemType::Header(HeaderItem::new(HEADER_TODAY.to_string(), 0)));

            for task in today_tasks {
                self.add_task_and_children_to_items(task, 0);
            }
        }
    }

    /// Build items for Tomorrow view
    fn build_tomorrow_items(&mut self) {
        use crate::ui::components::task_list_item_component::HeaderItem;

        self.items.push(TaskListItemType::Header(HeaderItem::new(
            HEADER_TOMORROW.to_string(),
            0,
        )));

        // Calculate tomorrow's date
        let today = Local::now().date_naive();
        let tomorrow = today + Duration::days(1);

        // Filter for root tasks due tomorrow
        let tasks: Vec<task::Model> = self
            .tasks
            .iter()
            .filter(|t| t.parent_uuid.is_none())
            .filter(|t| {
                if let Some(due_date_str) = &t.due_date {
                    if let Ok(due_date) = datetime::parse_date(due_date_str) {
                        due_date == tomorrow
                    } else {
                        false
                    }
                } else {
                    false
                }
            })
            .cloned()
            .collect();

        // SQL already provides proper ordering (completion status -> priority -> order_index)

        for task in tasks {
            self.add_task_and_children_to_items(task, 0);
        }
    }

    /// Build items for Upcoming view (with date sections)
    fn build_upcoming_items(&mut self) {
        use crate::ui::components::task_list_item_component::{HeaderItem, SeparatorItem};
        use std::collections::BTreeMap;

        let today = chrono::Local::now().date_naive();
        let mut overdue_tasks = Vec::new();
        let mut future_tasks_by_date: BTreeMap<chrono::NaiveDate, Vec<task::Model>> = BTreeMap::new();

        // Group tasks by date (only root tasks - subtasks will be added recursively)
        for task in self.tasks.iter().filter(|t| t.parent_uuid.is_none()) {
            if let Some(due_date_str) = &task.due_date {
                if let Ok(due_date) = datetime::parse_date(due_date_str) {
                    if due_date < today {
                        overdue_tasks.push(task.clone());
                    } else {
                        future_tasks_by_date.entry(due_date).or_default().push(task.clone());
                    }
                }
            }
        }

        // Add overdue section first
        if !overdue_tasks.is_empty() {
            self.items
                .push(TaskListItemType::Header(HeaderItem::new(HEADER_OVERDUE.to_string(), 0)));

            for task in overdue_tasks {
                self.add_task_and_children_to_items(task, 0);
            }
        }

        // Add future date sections
        for (due_date, tasks) in future_tasks_by_date {
            // Add separator before each new section
            if !self.items.is_empty() {
                self.items.push(TaskListItemType::Separator(SeparatorItem::new(0)));
            }

            // Format the date header
            let date_header = if due_date == today {
                HEADER_TODAY.to_string()
            } else if due_date == today + chrono::Duration::days(1) {
                HEADER_TOMORROW.to_string()
            } else {
                let weekday = due_date.format("%A").to_string();
                let formatted_date = due_date.format("%b %d").to_string();
                format!("📊 {} - {}", weekday, formatted_date)
            };

            self.items.push(TaskListItemType::Header(HeaderItem::new(date_header, 0)));

            for task in tasks {
                self.add_task_and_children_to_items(task, 0);
            }
        }
    }

    /// Build items for Project view (with section headers)
    fn build_project_items(&mut self, project_id: &Uuid) {
        use crate::ui::components::task_list_item_component::{HeaderItem, SeparatorItem};

        // Get sections for the current project
        let project_sections: Vec<_> = self
            .sections
            .iter()
            .filter(|section| &section.project_uuid == project_id)
            .cloned()
            .collect();
        let known_sections: HashSet<Uuid> = project_sections.iter().map(|section| section.uuid).collect();

        // Group tasks by section (only root tasks - subtasks will be added recursively).
        // A task pointing at a section we don't have (torn read across a sync, or a section
        // belonging to another project) falls back to the no-section bucket so it stays visible.
        let mut tasks_by_section: HashMap<Option<Uuid>, Vec<task::Model>> = HashMap::new();
        for task in self.tasks.iter().filter(|t| t.parent_uuid.is_none()) {
            if &task.project_uuid == project_id {
                let key = task.section_uuid.filter(|uuid| known_sections.contains(uuid));
                tasks_by_section.entry(key).or_default().push(task.clone());
            }
        }

        // Add tasks without a resolvable section first
        if let Some(tasks_without_section) = tasks_by_section.get(&None) {
            for task in tasks_without_section {
                self.add_task_and_children_to_items(task.clone(), 0);
            }
        }

        // Add sections with their tasks
        for section in project_sections {
            if let Some(section_tasks) = tasks_by_section.get(&Some(section.uuid)) {
                // Add separator before section
                if !self.items.is_empty() {
                    self.items.push(TaskListItemType::Separator(SeparatorItem::new(0)));
                }

                // Add section header
                self.items
                    .push(TaskListItemType::Header(HeaderItem::new(section.name.clone(), 0)));

                for task in section_tasks {
                    self.add_task_and_children_to_items(task.clone(), 0);
                }
            }
        }
    }

    /// Build items for Label view
    fn build_label_items(&mut self, _label_id: &Uuid) {
        // Filter tasks that have the specific label (only root tasks - subtasks will be added recursively)
        let filtered_tasks: Vec<task::Model> = self
            .tasks
            .iter()
            .filter(|task| task.parent_uuid.is_none()) // TODO: Add label filtering
            .cloned()
            .collect();

        for task in filtered_tasks {
            self.add_task_and_children_to_items(task, 0);
        }
    }

    /// Recursively add a task and its children to the items list
    fn add_task_and_children_to_items(&mut self, task: task::Model, depth: usize) {
        // Calculate child count
        let child_count = self.get_child_task_count(&task.uuid);

        // A collapsed task keeps its subtasks hidden behind its chevron.
        let expanded = self.is_expanded(&task.uuid);

        // Resolve the task's project name once, at build time
        let project_name = self
            .projects
            .iter()
            .find(|p| p.uuid == task.project_uuid)
            .map(|p| p.name.clone());

        // Create and add the task item
        // TODO: Load task-label relationships from database
        let task_item = TaskItem::new(task.clone(), depth, child_count, expanded, project_name, Vec::new());
        self.items.push(TaskListItemType::Task(Box::new(task_item)));

        // Collapsed: the subtask list stays hidden until the task is expanded
        if !expanded {
            return;
        }

        // Find and add children
        let task_id = task.uuid;
        let children: Vec<task::Model> = self
            .tasks
            .iter()
            .filter(|t| t.parent_uuid.as_ref() == Some(&task_id))
            .cloned()
            .collect();

        // Children are already ordered by SQL query (completion status -> priority -> order_index)

        // Recursively add each child and their descendants
        for child in children {
            self.add_task_and_children_to_items(child, depth + 1);
        }
    }

    fn update_list_state(&mut self) {
        // Count only selectable items
        let selectable_count = self.items.iter().filter(|item| item.is_selectable()).count();

        if selectable_count == 0 {
            self.selected_index = 0;
            self.list_state.select(None);
        } else {
            if self.selected_index >= selectable_count {
                self.selected_index = selectable_count.saturating_sub(1);
            }

            // Map logical selection to physical list index
            let physical_index = self.logical_to_physical_index(self.selected_index);
            self.list_state.select(physical_index);
        }

        // Scrollbar state will be refreshed during render when the viewport is known.
    }

    /// Convert logical selection index (among selectable items) to physical list index
    fn logical_to_physical_index(&self, logical_index: usize) -> Option<usize> {
        let mut selectable_count = 0;
        for (i, item) in self.items.iter().enumerate() {
            if item.is_selectable() {
                if selectable_count == logical_index {
                    return Some(i);
                }
                selectable_count += 1;
            }
        }
        None
    }

    /// Convert physical list index to logical selection index (among selectable items)
    fn physical_to_logical_index(&self, physical_index: usize) -> Option<usize> {
        if physical_index >= self.items.len() {
            return None;
        }

        // Check if the clicked item is selectable
        if !self.items[physical_index].is_selectable() {
            return None;
        }

        // Count selectable items up to the physical index
        let mut logical_index = 0;
        for (i, item) in self.items.iter().enumerate() {
            if item.is_selectable() {
                if i == physical_index {
                    return Some(logical_index);
                }
                logical_index += 1;
            }
        }
        None
    }

    /// Move the cursor onto `task_uuid` if the rebuilt list still holds it.
    ///
    /// The cursor is a position among selectable rows, so a reload that adds or removes a
    /// task above it silently slides it onto a different one.
    pub fn select_task(&mut self, task_uuid: Uuid) {
        let logical_index = self
            .items
            .iter()
            .filter(|item| item.is_selectable())
            .position(|item| matches!(item, TaskListItemType::Task(task_item) if task_item.task.uuid == task_uuid));

        if let Some(logical_index) = logical_index {
            self.selected_index = logical_index;
            self.update_list_state();
        }
    }

    pub fn get_selected_task(&self) -> Option<&task::Model> {
        // Find the currently selected task item
        if let Some(physical_index) = self.logical_to_physical_index(self.selected_index) {
            if let Some(TaskListItemType::Task(task_item)) = self.items.get(physical_index) {
                return Some(&task_item.task);
            }
        }
        None
    }

    /// Handle mouse events
    pub fn handle_mouse(&mut self, mouse: MouseEvent, area: Rect) -> Action {
        // Check if mouse is within the task list area
        let is_in_area = mouse.column >= area.x
            && mouse.column < area.x + area.width
            && mouse.row >= area.y
            && mouse.row < area.y + area.height;

        if !is_in_area {
            return Action::None;
        }

        match mouse.kind {
            // Left click for task selection
            MouseEventKind::Down(MouseButton::Left) => {
                if mouse.row > area.y && mouse.row < area.y + area.height - 1 {
                    let local_index = (mouse.row - area.y - 1) as usize;
                    let clicked_index = self.list_state.offset() + local_index;

                    // Guard against clicks beyond the available data
                    if clicked_index >= self.items.len() {
                        return Action::None;
                    }

                    // Convert physical index to logical selection index
                    if let Some(logical_index) = self.physical_to_logical_index(clicked_index) {
                        self.selected_index = logical_index;
                        self.update_list_state();

                        // A click on a parent task's chevron toggles its subtask
                        // list instead of just selecting the row; the border
                        // takes up the area's first column.
                        if let Some(TaskListItemType::Task(task_item)) = self.items.get(clicked_index) {
                            if task_item.child_count > 0 {
                                let content_column = mouse.column.saturating_sub(area.x + 1);
                                if task_item.chevron_columns().contains(&content_column) {
                                    let task_uuid = task_item.task.uuid;
                                    self.toggle_task(task_uuid);
                                }
                            }
                        }
                    }
                }
                Action::None
            }
            // Mouse wheel for scrolling
            MouseEventKind::ScrollUp => {
                self.previous_task();
                Action::None
            }
            MouseEventKind::ScrollDown => {
                self.next_task();
                Action::None
            }
            _ => Action::None,
        }
    }

    /// Get child task count for a parent task
    fn get_child_task_count(&self, parent_id: &Uuid) -> usize {
        self.tasks.iter().filter(|t| t.parent_uuid.as_ref() == Some(parent_id)).count()
    }

    /// Whether the current view shows `task_uuid`'s subtask list.
    fn is_expanded(&self, task_uuid: &Uuid) -> bool {
        self.expanded_tasks
            .get(&self.sidebar_selection)
            .is_some_and(|expanded| expanded.contains(task_uuid))
    }

    /// Expand the selected task's subtask list in the current view.
    ///
    /// One press reveals one level: every child keeps its own collapsed state,
    /// so grandchildren stay hidden until the child is expanded too.
    fn expand_selected(&mut self) {
        if let Some(uuid) = self.get_selected_task().map(|task| task.uuid) {
            self.expand_task(uuid);
        }
    }

    /// Collapse the selected task's subtask list in the current view.
    ///
    /// Expansion entries deeper in the tree are kept, so expanding the task
    /// again restores its sub-lists the way they were.
    fn collapse_selected(&mut self) {
        if let Some(uuid) = self.get_selected_task().map(|task| task.uuid) {
            self.collapse_task(uuid);
        }
    }

    /// Expand `task_uuid`'s subtask list in the current view, if it has one.
    ///
    /// One call reveals one level: every child keeps its own collapsed state,
    /// so grandchildren stay hidden until the child is expanded too.
    fn expand_task(&mut self, task_uuid: Uuid) {
        if self.get_child_task_count(&task_uuid) > 0 && !self.is_expanded(&task_uuid) {
            self.expanded_tasks.entry(self.sidebar_selection).or_default().insert(task_uuid);
            self.build_item_list();
            self.update_list_state();
        }
    }

    /// Collapse `task_uuid`'s subtask list in the current view.
    ///
    /// Expansion entries deeper in the tree are kept, so expanding the task
    /// again restores its sub-lists the way they were.
    fn collapse_task(&mut self, task_uuid: Uuid) {
        if self.is_expanded(&task_uuid) {
            if let Some(expanded) = self.expanded_tasks.get_mut(&self.sidebar_selection) {
                expanded.remove(&task_uuid);
            }
            self.build_item_list();
            self.update_list_state();
        }
    }

    /// Flip `task_uuid`'s subtask list between expanded and collapsed.
    fn toggle_task(&mut self, task_uuid: Uuid) {
        if self.is_expanded(&task_uuid) {
            self.collapse_task(task_uuid);
        } else {
            self.expand_task(task_uuid);
        }
    }

    /// Create the list items for rendering
    fn create_list_items(&self, _rect: Rect) -> Vec<RatatuiListItem<'static>> {
        self.items
            .iter()
            .map(|item| {
                item.render(false, &self.display_config, &self.theme) // Selection styling handled by List widget
            })
            .collect()
    }

    /// Navigate to the next selectable item
    fn next_task(&mut self) {
        let selectable_count = self.items.iter().filter(|item| item.is_selectable()).count();
        if selectable_count > 0 {
            self.selected_index = (self.selected_index + 1) % selectable_count;
            self.update_list_state();
        }
    }

    /// Navigate to the previous selectable item
    fn previous_task(&mut self) {
        let selectable_count = self.items.iter().filter(|item| item.is_selectable()).count();
        if selectable_count > 0 {
            self.selected_index = if self.selected_index == 0 {
                selectable_count - 1
            } else {
                self.selected_index - 1
            };
            self.update_list_state();
        }
    }

    /// Scroll the task list one viewport page up (PageUp).
    ///
    /// The cursor stays on its screen row while the list scrolls under it;
    /// once the first page is reached, further paging moves the cursor to
    /// the first task instead.
    fn page_up(&mut self) {
        let selectable_count = self.items.iter().filter(|item| item.is_selectable()).count();
        if selectable_count == 0 {
            return;
        }

        let viewport_height = self.viewport_height;
        let offset = self.list_state.offset();
        // Clamp so a stale offset (e.g. after the list shrank) cannot page past the end.
        let max_offset = self.items.len().saturating_sub(viewport_height);
        let new_offset = offset.saturating_sub(viewport_height).min(max_offset);

        if new_offset == offset {
            // Already on the first page (or the viewport is not known yet):
            // move the cursor to the first task.
            self.selected_index = 0;
            self.update_list_state();
            return;
        }

        // Keep the cursor on its screen row. Paging up reveals earlier rows,
        // so when the target row is not selectable (a section header or a
        // separator), prefer the closest selectable row above it.
        let screen_row = self
            .logical_to_physical_index(self.selected_index)
            .map_or(0, |physical| physical.saturating_sub(offset));
        let target = (new_offset + screen_row).min(self.items.len() - 1);
        if let Some(logical) = self.nearest_selectable_logical_index(target, false) {
            self.selected_index = logical;
            self.update_list_state();
            *self.list_state.offset_mut() = new_offset;
        }
    }

    /// Scroll the task list one viewport page down (PageDown).
    ///
    /// The cursor stays on its screen row while the list scrolls under it;
    /// once the last page is reached, further paging moves the cursor to
    /// the last task instead.
    fn page_down(&mut self) {
        let selectable_count = self.items.iter().filter(|item| item.is_selectable()).count();
        if selectable_count == 0 {
            return;
        }

        let viewport_height = self.viewport_height;
        let offset = self.list_state.offset();
        let max_offset = self.items.len().saturating_sub(viewport_height);
        let new_offset = offset.saturating_add(viewport_height).min(max_offset);

        if new_offset == offset {
            // Already on the last page (or the viewport is not known yet):
            // move the cursor to the last task.
            self.selected_index = selectable_count - 1;
            self.update_list_state();
            return;
        }

        // Keep the cursor on its screen row. Paging down reveals later rows,
        // so when the target row is not selectable (a section header or a
        // separator), prefer the closest selectable row below it.
        let screen_row = self
            .logical_to_physical_index(self.selected_index)
            .map_or(0, |physical| physical.saturating_sub(offset));
        let target = (new_offset + screen_row).min(self.items.len() - 1);
        if let Some(logical) = self.nearest_selectable_logical_index(target, true) {
            self.selected_index = logical;
            self.update_list_state();
            *self.list_state.offset_mut() = new_offset;
        }
    }

    /// Find the logical index of the selectable item closest to `physical`,
    /// searching outward from it.
    ///
    /// Equidistant candidates are resolved in favour of the `prefer_after`
    /// side (the direction the list is paging towards), so the cursor never
    /// drifts against the paging direction.
    fn nearest_selectable_logical_index(&self, physical: usize, prefer_after: bool) -> Option<usize> {
        let len = self.items.len();
        for distance in 0..len {
            let before = physical.checked_sub(distance);
            let after = physical.checked_add(distance);
            let (first, second) = if prefer_after { (after, before) } else { (before, after) };
            for candidate in [first, second].into_iter().flatten() {
                if candidate < len && self.items[candidate].is_selectable() {
                    return self.physical_to_logical_index(candidate);
                }
            }
        }
        None
    }
}

impl Component for TaskListComponent {
    fn handle_key_events(&mut self, key: KeyEvent) -> Action {
        // Strict focus: without it the task list ignores every key, and the
        // event cascade falls through to the global bindings.
        if !self.focused {
            return Action::None;
        }

        match key.code {
            KeyCode::Up | KeyCode::Char('k') => {
                self.previous_task();
                Action::None
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.next_task();
                Action::None
            }
            KeyCode::PageUp => {
                self.page_up();
                Action::None
            }
            KeyCode::PageDown => {
                self.page_down();
                Action::None
            }
            KeyCode::Home => {
                self.selected_index = 0;
                self.update_list_state();
                Action::None
            }
            KeyCode::End => {
                let selectable_count = self.items.iter().filter(|item| item.is_selectable()).count();
                if selectable_count > 0 {
                    self.selected_index = selectable_count - 1;
                    self.update_list_state();
                }
                Action::None
            }
            KeyCode::Right => {
                self.expand_selected();
                Action::None
            }
            KeyCode::Left => {
                self.collapse_selected();
                Action::None
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                if let Some(task) = self.get_selected_task() {
                    // Smart toggle: restore if deleted/completed, otherwise complete
                    if task.is_deleted || task.is_completed {
                        Action::RestoreTask(task.uuid)
                    } else {
                        Action::CompleteTask(task.uuid)
                    }
                } else {
                    Action::None
                }
            }
            KeyCode::Char('a') => {
                // When viewing a specific project, preselect it as the default project
                let default_project_uuid = match self.sidebar_selection {
                    SidebarSelection::Project(uuid) => Some(uuid),
                    _ => None,
                };
                Action::ShowDialog(DialogType::TaskCreation { default_project_uuid })
            }
            KeyCode::Char('e') => {
                if let Some(task) = self.get_selected_task() {
                    Action::ShowDialog(DialogType::TaskEdit {
                        task_uuid: task.uuid,
                        content: task.content.clone(),
                        project_uuid: task.project_uuid,
                    })
                } else {
                    Action::None
                }
            }
            KeyCode::Delete | KeyCode::Char('d') => {
                if let Some(task) = self.get_selected_task() {
                    // If task is already deleted, restore it; otherwise show delete confirmation
                    if task.is_deleted {
                        Action::RestoreTask(task.uuid)
                    } else {
                        Action::ShowDialog(DialogType::DeleteConfirmation {
                            item_type: "task".to_string(),
                            item_uuid: task.uuid,
                        })
                    }
                } else {
                    Action::None
                }
            }
            KeyCode::Char('p') => {
                if let Some(task) = self.get_selected_task() {
                    Action::CyclePriority(task.uuid)
                } else {
                    Action::None
                }
            }
            KeyCode::Char(c @ ('t' | 'T' | 'w' | 'W')) => {
                let due = match c {
                    't' => Due::Today,
                    'T' => Due::Tomorrow,
                    'w' => Due::NextWeek,
                    _ => Due::Weekend,
                };
                if let Some(task) = self.get_selected_task() {
                    info!("Task list key: '{c}' - setting task '{}' due {due:?}", task.content);
                    Action::SetTaskDue(task.uuid, due)
                } else {
                    info!("Task list key: '{c}' - no task selected");
                    Action::ShowDialog(DialogType::Info(UI_NO_TASK_SELECTED_DUE_DATE.to_string()))
                }
            }
            KeyCode::Char('y') => {
                if let Some(task) = self.get_selected_task() {
                    Action::CopyTaskToClipboard(task.uuid)
                } else {
                    Action::None
                }
            }
            _ => Action::None,
        }
    }

    fn render(&mut self, f: &mut Frame, rect: Rect) {
        let total_items = self.items.len();

        // Calculate areas for list and scrollbar using helper
        let (list_area, scrollbar_area) = ScrollbarHelper::calculate_areas(rect, total_items);

        let tasks_list = if self.items.is_empty() {
            // Show contextual empty state message
            let empty_message = match &self.sidebar_selection {
                SidebarSelection::Today => "No tasks due today. Press 'a' to create a task or 'r' to sync.",
                SidebarSelection::Tomorrow => "No tasks due tomorrow. Press 'a' to create a task or 'r' to sync.",
                _ if self.projects.is_empty() => {
                    "No projects available. Press 'r' to sync, or Tab then 'a' to create a project."
                }
                _ => "No tasks in this view. Press 'a' to create a task.",
            };

            List::new(vec![RatatuiListItem::new(empty_message)])
        } else {
            List::new(self.create_list_items(list_area))
                .highlight_style(Style::default().bg(self.theme.selection_bg).add_modifier(Modifier::BOLD))
        };

        // The focused panel announces itself with an accent border and title.
        let (title_style, border_style) = if self.focused {
            (
                Style::default().fg(self.theme.accent),
                Style::default().fg(self.theme.accent),
            )
        } else {
            (
                Style::default().fg(self.theme.text),
                Style::default().fg(self.theme.border),
            )
        };

        let tasks_list = tasks_list.block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .title("Tasks")
                .title_style(title_style)
                .border_style(border_style),
        );

        // Update scrollbar state with current position and viewport info
        let available_height = rect.height.saturating_sub(2) as usize;
        self.viewport_height = available_height;
        let current_position = self.list_state.selected().unwrap_or(0);
        self.scrollbar_helper
            .update_state(total_items, current_position, Some(available_height));

        f.render_stateful_widget(tasks_list, list_area, &mut self.list_state);

        // Render scrollbar using helper
        self.scrollbar_helper.render(f, scrollbar_area, self.theme.text_muted);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyModifiers;

    fn make_tasks(count: usize, due_date: &str, prefix: &str) -> Vec<task::Model> {
        (0..count)
            .map(|i| task::Model {
                uuid: Uuid::new_v4(),
                backend_uuid: Uuid::new_v4(),
                remote_id: format!("remote-{prefix}-{i}"),
                content: format!("{prefix} {i}"),
                description: None,
                project_uuid: Uuid::new_v4(),
                section_uuid: None,
                parent_uuid: None,
                priority: 1,
                order_index: i as i32,
                due_date: Some(due_date.to_string()),
                due_datetime: None,
                is_recurring: false,
                deadline: None,
                duration: None,
                is_completed: false,
                is_deleted: false,
            })
            .collect()
    }

    fn component_with(tasks: Vec<task::Model>, viewport_height: usize) -> TaskListComponent {
        let mut component = TaskListComponent::new();
        component.update_data(tasks, Vec::new(), Vec::new(), Vec::new(), SidebarSelection::Today);
        component.viewport_height = viewport_height;
        component
    }

    fn press(component: &mut TaskListComponent, code: KeyCode) {
        component.handle_key_events(KeyEvent::new(code, KeyModifiers::NONE));
    }

    fn selected_content(component: &TaskListComponent) -> String {
        component.get_selected_task().expect("a task is selected").content.clone()
    }

    #[test]
    fn page_down_keeps_cursor_on_the_same_screen_row() {
        // Today view layout: one "Today" header row, then one row per task.
        let mut component = component_with(make_tasks(30, &datetime::format_today(), "task"), 10);
        assert_eq!(component.items.len(), 31);

        // The cursor starts on "task 0" (screen row 1, right under the header).
        press(&mut component, KeyCode::PageDown);
        assert_eq!(component.list_state.offset(), 10);
        assert_eq!(selected_content(&component), "task 10");

        press(&mut component, KeyCode::PageDown);
        assert_eq!(component.list_state.offset(), 20);
        assert_eq!(selected_content(&component), "task 20");

        // The last full page starts at offset 21; scrolling clamps to it.
        press(&mut component, KeyCode::PageDown);
        assert_eq!(component.list_state.offset(), 21);
        assert_eq!(selected_content(&component), "task 21");

        // Paging on the last page moves the cursor to the last task instead.
        press(&mut component, KeyCode::PageDown);
        assert_eq!(component.list_state.offset(), 21);
        assert_eq!(selected_content(&component), "task 29");
    }

    #[test]
    fn page_up_keeps_cursor_on_the_same_screen_row() {
        let mut component = component_with(make_tasks(30, &datetime::format_today(), "task"), 10);

        // Walk down two pages first: offset 20, cursor on "task 20".
        press(&mut component, KeyCode::PageDown);
        press(&mut component, KeyCode::PageDown);
        assert_eq!(component.list_state.offset(), 20);
        assert_eq!(selected_content(&component), "task 20");

        press(&mut component, KeyCode::PageUp);
        assert_eq!(component.list_state.offset(), 10);
        assert_eq!(selected_content(&component), "task 10");

        press(&mut component, KeyCode::PageUp);
        assert_eq!(component.list_state.offset(), 0);
        assert_eq!(selected_content(&component), "task 0");

        // Paging on the first page moves the cursor to the first task instead.
        press(&mut component, KeyCode::PageUp);
        assert_eq!(component.list_state.offset(), 0);
        assert_eq!(selected_content(&component), "task 0");
    }

    #[test]
    fn page_keys_jump_to_ends_when_the_list_fits_one_screen() {
        let mut component = component_with(make_tasks(5, &datetime::format_today(), "task"), 10);
        assert_eq!(component.items.len(), 6);

        press(&mut component, KeyCode::PageDown);
        assert_eq!(component.list_state.offset(), 0);
        assert_eq!(selected_content(&component), "task 4");

        press(&mut component, KeyCode::PageUp);
        assert_eq!(component.list_state.offset(), 0);
        assert_eq!(selected_content(&component), "task 0");
    }

    #[test]
    fn page_keys_before_the_first_render_jump_to_ends() {
        // viewport_height is unknown until the first render; paging must
        // degrade to the edge behaviour instead of mis-scrolling.
        let mut component = component_with(make_tasks(30, &datetime::format_today(), "task"), 0);

        press(&mut component, KeyCode::PageDown);
        assert_eq!(selected_content(&component), "task 29");

        press(&mut component, KeyCode::PageUp);
        assert_eq!(selected_content(&component), "task 0");
    }

    #[test]
    fn page_keys_snap_the_cursor_onto_a_task_around_headers() {
        // Two overdue and two due-today tasks produce:
        // [Overdue header, overdue 0, overdue 1, separator, Today header, today 0, today 1]
        let mut tasks = make_tasks(2, &datetime::format_date_with_offset(-1), "overdue");
        tasks.extend(make_tasks(2, &datetime::format_today(), "today"));
        let mut component = component_with(tasks, 3);
        assert_eq!(component.items.len(), 7);

        // The cursor starts on "overdue 0" (screen row 1). Paging down lands
        // its screen row on the "Today" header, so it snaps to the task
        // below it (the paging direction).
        press(&mut component, KeyCode::PageDown);
        assert_eq!(component.list_state.offset(), 3);
        assert_eq!(selected_content(&component), "today 0");

        press(&mut component, KeyCode::PageDown);
        assert_eq!(component.list_state.offset(), 4);
        assert_eq!(selected_content(&component), "today 1");

        // Paging back up: the cursor row lands on the separator and snaps
        // to the task above it.
        press(&mut component, KeyCode::PageUp);
        assert_eq!(component.list_state.offset(), 1);
        assert_eq!(selected_content(&component), "overdue 1");
    }

    #[test]
    fn page_keys_do_nothing_without_tasks() {
        let mut component = component_with(Vec::new(), 10);
        assert!(component.items.is_empty());

        press(&mut component, KeyCode::PageDown);
        press(&mut component, KeyCode::PageUp);

        assert_eq!(component.selected_index, 0);
        assert!(component.list_state.selected().is_none());
        assert_eq!(component.list_state.offset(), 0);
        assert!(component.get_selected_task().is_none());
    }

    #[test]
    fn keys_are_ignored_without_focus() {
        let mut component = component_with(make_tasks(3, &datetime::format_today(), "task"), 10);
        component.set_focused(false);

        for code in [
            KeyCode::Char('j'),
            KeyCode::Char('k'),
            KeyCode::Char('a'),
            KeyCode::Char('t'),
            KeyCode::End,
            KeyCode::PageDown,
        ] {
            assert!(
                matches!(
                    component.handle_key_events(KeyEvent::new(code, KeyModifiers::NONE)),
                    Action::None
                ),
                "{code:?} should be ignored while the task list has no focus"
            );
        }
        assert_eq!(selected_content(&component), "task 0", "the cursor must not move");
    }

    #[test]
    fn home_and_end_jump_to_the_first_and_last_task() {
        let mut component = component_with(make_tasks(3, &datetime::format_today(), "task"), 10);

        press(&mut component, KeyCode::End);
        assert_eq!(selected_content(&component), "task 2");

        press(&mut component, KeyCode::Home);
        assert_eq!(selected_content(&component), "task 0");
    }

    #[test]
    fn due_date_keys_act_on_the_selected_task() {
        let mut component = component_with(make_tasks(2, &datetime::format_today(), "task"), 10);
        press(&mut component, KeyCode::Char('j')); // cursor on "task 1"

        let action = component.handle_key_events(KeyEvent::new(KeyCode::Char('t'), KeyModifiers::NONE));
        let selected_uuid = component.get_selected_task().expect("a task is selected").uuid;
        assert!(
            matches!(action, Action::SetTaskDue(uuid, Due::Today) if uuid == selected_uuid),
            "'t' should set the selected task due today, got {action:?}"
        );

        let action = component.handle_key_events(KeyEvent::new(KeyCode::Char('W'), KeyModifiers::NONE));
        assert!(
            matches!(action, Action::SetTaskDue(_, Due::Weekend)),
            "'W' should set the selected task due next Saturday, got {action:?}"
        );
    }

    #[test]
    fn due_date_keys_explain_themselves_without_a_selected_task() {
        let mut component = component_with(Vec::new(), 10);

        let action = component.handle_key_events(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE));
        assert!(
            matches!(action, Action::ShowDialog(DialogType::Info(_))),
            "'w' without a task should open an info dialog, got {action:?}"
        );
    }

    fn make_task(content: &str, parent_uuid: Option<Uuid>) -> task::Model {
        let mut task = make_tasks(1, &datetime::format_today(), content).remove(0);
        task.content = content.to_string();
        task.remote_id = content.to_string();
        task.parent_uuid = parent_uuid;
        task
    }

    /// parent → child → grandchild, plus an unrelated root leaf task,
    /// all in one project and all due today.
    fn make_task_tree() -> Vec<task::Model> {
        let project_uuid = Uuid::new_v4();
        let mut parent = make_task("parent", None);
        let mut child = make_task("child", Some(parent.uuid));
        let mut grandchild = make_task("grandchild", Some(child.uuid));
        let mut leaf = make_task("leaf", None);
        for task in [&mut parent, &mut child, &mut grandchild, &mut leaf] {
            task.project_uuid = project_uuid;
        }
        vec![parent, child, grandchild, leaf]
    }

    fn task_contents(component: &TaskListComponent) -> Vec<String> {
        component
            .items
            .iter()
            .filter_map(|item| match item {
                TaskListItemType::Task(task_item) => Some(task_item.task.content.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn subtasks_start_collapsed() {
        let component = component_with(make_task_tree(), 10);

        // Only the root tasks show; the parent carries the collapsed-subtasks chevron.
        assert_eq!(task_contents(&component), vec!["parent", "leaf"]);
        let parent = component
            .items
            .iter()
            .find_map(|item| match item {
                TaskListItemType::Task(task_item) if task_item.task.content == "parent" => Some(task_item),
                _ => None,
            })
            .expect("the parent is rendered");
        assert_eq!(parent.child_count, 1);
        assert!(!parent.expanded);
    }

    #[test]
    fn right_expands_one_level_at_a_time() {
        let mut component = component_with(make_task_tree(), 10);

        press(&mut component, KeyCode::Right);
        assert_eq!(task_contents(&component), vec!["parent", "child", "leaf"]);
        // The child still hides the grandchild, and the cursor stays on the parent.
        assert_eq!(selected_content(&component), "parent");

        // Expanding an already-expanded parent changes nothing.
        press(&mut component, KeyCode::Right);
        assert_eq!(task_contents(&component), vec!["parent", "child", "leaf"]);

        // Expanding the child reveals the grandchild: one level per press.
        press(&mut component, KeyCode::Down);
        assert_eq!(selected_content(&component), "child");
        press(&mut component, KeyCode::Right);
        assert_eq!(task_contents(&component), vec!["parent", "child", "grandchild", "leaf"]);
    }

    #[test]
    fn left_collapses_the_subtask_list() {
        let mut component = component_with(make_task_tree(), 10);
        press(&mut component, KeyCode::Right);
        press(&mut component, KeyCode::Down);
        press(&mut component, KeyCode::Right);
        assert_eq!(task_contents(&component), vec!["parent", "child", "grandchild", "leaf"]);

        // Collapsing the parent hides the child and grandchild with it,
        // and the cursor stays on the parent.
        press(&mut component, KeyCode::Up);
        press(&mut component, KeyCode::Left);
        assert_eq!(task_contents(&component), vec!["parent", "leaf"]);
        assert_eq!(selected_content(&component), "parent");

        // Expanding again restores the remembered sub-lists: the child is
        // still expanded, so the grandchild shows immediately.
        press(&mut component, KeyCode::Right);
        assert_eq!(task_contents(&component), vec!["parent", "child", "grandchild", "leaf"]);
    }

    #[test]
    fn left_and_right_do_nothing_on_a_leaf() {
        let mut component = component_with(make_task_tree(), 10);

        // A task without subtasks ignores both keys.
        press(&mut component, KeyCode::Down);
        assert_eq!(selected_content(&component), "leaf");
        press(&mut component, KeyCode::Right);
        press(&mut component, KeyCode::Left);
        assert_eq!(task_contents(&component), vec!["parent", "leaf"]);
        assert_eq!(selected_content(&component), "leaf");

        // Left on an already-collapsed parent changes nothing either.
        press(&mut component, KeyCode::Up);
        press(&mut component, KeyCode::Left);
        assert_eq!(task_contents(&component), vec!["parent", "leaf"]);
    }

    #[test]
    fn expansion_state_is_per_view() {
        let tasks = make_task_tree();
        let project_uuid = tasks[0].project_uuid;
        let mut component = TaskListComponent::new();

        component.update_data(
            tasks.clone(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            SidebarSelection::Today,
        );
        press(&mut component, KeyCode::Right);
        assert_eq!(task_contents(&component), vec!["parent", "child", "leaf"]);

        // The same task in its project view stays collapsed there.
        component.update_data(
            tasks.clone(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            SidebarSelection::Project(project_uuid),
        );
        assert_eq!(task_contents(&component), vec!["parent", "leaf"]);

        // Back in Today, the expansion is remembered.
        component.update_data(tasks, Vec::new(), Vec::new(), Vec::new(), SidebarSelection::Today);
        assert_eq!(task_contents(&component), vec!["parent", "child", "leaf"]);
    }

    #[test]
    fn expansion_survives_a_data_reload() {
        let tasks = make_task_tree();
        let mut component = component_with(tasks.clone(), 10);
        press(&mut component, KeyCode::Right);

        // A background sync rebuilds the list without touching the expansion state.
        component.update_data(tasks, Vec::new(), Vec::new(), Vec::new(), SidebarSelection::Today);
        assert_eq!(task_contents(&component), vec!["parent", "child", "leaf"]);
    }
}
