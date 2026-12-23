//! Sidebar navigation component for the Terminalist application.
//!
//! This component provides the main navigation interface, allowing users to switch
//! between different views (Today, Tomorrow, Upcoming) and browse projects and labels.
//! It handles keyboard and mouse navigation with proper visual feedback.

use crate::entities::{label, project};
use crate::theme::Theme;
use crate::ui::components::scrollbar_helper::ScrollbarHelper;
use crate::ui::components::sidebar_item_component::{GroupKind, SidebarItem, SidebarItemType};
use crate::ui::core::actions::{Action, DialogType};
use crate::ui::core::{Component, SidebarSelection};
use crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    layout::Rect,
    style::Style,
    widgets::{Block, BorderType, Borders, List, ListItem, ListState},
    Frame,
};
use std::collections::HashMap;
use uuid::Uuid;

/// Navigation sidebar component for switching between views, projects, and labels.
///
/// The sidebar provides a hierarchical navigation structure:
/// - The Inbox project (top-level, outside any group)
/// - Special views (Today, Tomorrow, Upcoming)
/// - Labels group (collapsible header, all labels under it)
/// - Projects group (collapsible header, all non-inbox projects under it)
///
/// Features:
/// - Keyboard navigation (Up/Down arrows, Enter to select)
/// - Mouse support (click to select)
/// - Visual indicators for the current selection
/// - Dynamic updates when projects/labels change
/// - Icon support for better visual organization
pub struct SidebarComponent {
    pub selection: SidebarSelection,
    pub projects: Vec<project::Model>,
    pub labels: Vec<label::Model>,
    items: Vec<SidebarItemType>,
    folder_states: HashMap<String, bool>,
    /// Whether the Labels/Projects groups are expanded. Both start folded:
    /// the sidebar opens compact, and the group holding the active view
    /// reveals itself on the first data sync.
    labels_expanded: bool,
    projects_expanded: bool,
    list_state: ListState,
    scroll_position: usize, // Virtual scroll position for view
    scrollbar_helper: ScrollbarHelper,
    theme: Theme,
}

/// What an H/L keypress folds: a project's subprojects, or a whole group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FoldTarget {
    Project(Uuid),
    Group(GroupKind),
}

impl Default for SidebarComponent {
    fn default() -> Self {
        Self::new()
    }
}

impl SidebarComponent {
    pub fn new() -> Self {
        let mut list_state = ListState::default();
        list_state.select(Some(0)); // Start with Today selected
        Self {
            selection: SidebarSelection::Today,
            projects: Vec::new(),
            labels: Vec::new(),
            items: Vec::new(),
            folder_states: HashMap::new(),
            labels_expanded: false,
            projects_expanded: false,
            list_state,
            scroll_position: 0,
            scrollbar_helper: ScrollbarHelper::new(),
            theme: Theme::default(),
        }
    }

    pub fn update_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    pub fn update_data(&mut self, projects: Vec<project::Model>, labels: Vec<label::Model>) {
        self.projects = projects;
        self.labels = labels;
        // A cursor resting on a group header stays put across data refreshes:
        // the app resyncs after every event, so re-anchoring here unconditionally
        // would pull the cursor off a header right after J/K moved it there.
        // It also means the user just folded that group, so it stays folded.
        let cursor_on_header = self
            .list_state
            .selected()
            .and_then(|index| self.items.get(index))
            .is_some_and(|item| matches!(item, SidebarItemType::Group { .. }));
        // Rebuild items list when data changes
        self.build_item_list();
        if !cursor_on_header {
            // Keep the active view visible: if its group is folded (a fresh
            // start with a default project, say), reveal it before anchoring.
            self.reveal_selection();
        }
        // Reset scroll when data changes
        self.scroll_position = 0;
        if cursor_on_header {
            // The header row itself is stable across rebuilds; just keep the cursor in bounds.
            self.clamp_cursor();
            let cursor = self.list_state.selected().unwrap_or(0);
            self.scrollbar_helper.update_state(self.total_items(), cursor, None);
        } else {
            self.update_list_state();
        }
    }

    /// Build the flattened list of sidebar items, respecting group and folder
    /// expanded/collapsed states. Display order: Inbox, Today, Tomorrow,
    /// Upcoming, Labels group, Projects group.
    fn build_item_list(&mut self) {
        self.items.clear();

        // The inbox project stays top-level, outside any group.
        if let Some(inbox) = self.projects.iter().find(|project| project.is_inbox_project) {
            self.items.push(SidebarItemType::Project {
                project: inbox.clone(),
                depth: 0,
                has_children: false,
                is_expanded: true,
            });
        }

        // Add special views (always visible)
        self.items.push(SidebarItemType::SpecialView {
            name: "Today".to_string(),
            selection: SidebarSelection::Today,
        });
        self.items.push(SidebarItemType::SpecialView {
            name: "Tomorrow".to_string(),
            selection: SidebarSelection::Tomorrow,
        });
        self.items.push(SidebarItemType::SpecialView {
            name: "Upcoming".to_string(),
            selection: SidebarSelection::Upcoming,
        });

        // Labels group
        self.items.push(SidebarItemType::Group {
            kind: GroupKind::Labels,
            is_expanded: self.labels_expanded,
        });
        if self.labels_expanded {
            for label in &self.labels {
                self.items.push(SidebarItemType::Label { label: label.clone() });
            }
        }

        // Projects group (sorted hierarchically), respecting fold states
        self.items.push(SidebarItemType::Group {
            kind: GroupKind::Projects,
            is_expanded: self.projects_expanded,
        });
        if self.projects_expanded {
            // Clone the data we need before mutating self.items
            let sorted_projects: Vec<project::Model> = self.get_sorted_projects().into_iter().cloned().collect();

            // Build a map of which projects have children
            let mut has_children_map: HashMap<Uuid, bool> = HashMap::new();
            for project in sorted_projects.iter() {
                if let Some(parent_uuid) = project.parent_uuid {
                    has_children_map.insert(parent_uuid, true);
                }
            }

            // The inbox renders outside the group; everything else nests under the header.
            let group_projects: Vec<&project::Model> =
                sorted_projects.iter().filter(|project| !project.is_inbox_project).collect();

            for project in group_projects.iter() {
                // Check if this project is a child of a collapsed parent
                if let Some(parent_uuid) = project.parent_uuid {
                    let parent_key = parent_uuid.to_string();
                    if let Some(&is_expanded) = self.folder_states.get(&parent_key) {
                        if !is_expanded {
                            // Skip this child project if parent is collapsed
                            continue;
                        }
                    }
                }

                // Depth counts the Projects group as the top of the hierarchy:
                // a top-level project sits one level under the header, a
                // subproject one more.
                let depth = 1 + usize::from(project.parent_uuid.is_some());
                let has_children = has_children_map.get(&project.uuid).copied().unwrap_or(false);
                let is_expanded = self.folder_states.get(&project.uuid.to_string()).copied().unwrap_or(true); // Default to expanded

                self.items.push(SidebarItemType::Project {
                    project: (*project).clone(),
                    depth,
                    has_children,
                    is_expanded,
                });
            }
        }
    }

    /// What an H/L keypress would fold at `index`, if anything: a project
    /// folder with children, or a Labels/Projects group header.
    fn fold_target_at(&self, index: usize) -> Option<FoldTarget> {
        match self.items.get(index)? {
            SidebarItemType::Project {
                project, has_children, ..
            } if *has_children => Some(FoldTarget::Project(project.uuid)),
            SidebarItemType::Group { kind, .. } => Some(FoldTarget::Group(*kind)),
            _ => None,
        }
    }

    /// Collapse or expand `target` and rebuild the list. The cursor stays on
    /// its row: a header never moves when the rows below it are hidden or
    /// revealed.
    fn set_folder_expanded(&mut self, target: FoldTarget, expanded: bool) {
        match target {
            FoldTarget::Project(uuid) => {
                self.folder_states.insert(uuid.to_string(), expanded);
            }
            FoldTarget::Group(GroupKind::Labels) => self.labels_expanded = expanded,
            FoldTarget::Group(GroupKind::Projects) => self.projects_expanded = expanded,
        }
        self.build_item_list();
        self.clamp_cursor();
    }

    /// Keep the cursor inside the rebuilt item list.
    fn clamp_cursor(&mut self) {
        if let Some(index) = self.list_state.selected() {
            if index >= self.items.len() {
                let last = self.items.len().saturating_sub(1);
                self.list_state.select(Some(last));
            }
        }
    }

    /// The flattened sidebar rows, in display order.
    pub fn items(&self) -> &[SidebarItemType] {
        &self.items
    }

    /// Get total number of items in the sidebar
    fn total_items(&self) -> usize {
        self.items.len()
    }

    /// Scroll the viewport up (showing earlier items)
    fn scroll_up(&mut self) {
        if self.scroll_position > 0 {
            self.scroll_position -= 1;
            self.update_scroll_state();
        }
    }

    /// Scroll the viewport down (showing later items)
    fn scroll_down(&mut self) {
        let total_items = self.total_items();
        if self.scroll_position + 1 < total_items {
            self.scroll_position += 1;
            self.update_scroll_state();
        }
    }

    /// Update list state and scrollbar for scrolling (different from selection)
    fn update_scroll_state(&mut self) {
        // Set list state to show the scroll position, which causes ratatui to scroll
        self.list_state.select(Some(self.scroll_position));

        // Update scrollbar based on scroll position
        let total_items = self.total_items();
        self.scrollbar_helper.update_state(total_items, self.scroll_position, None);
    }

    /// Update list state to reflect current selection (not scroll position)
    fn update_list_state(&mut self) {
        // Find the index of the current selection
        let selection_index = self.selection_to_index(&self.selection);
        self.list_state.select(Some(selection_index));

        // Update scrollbar state for selection-based positioning
        let total_items = self.total_items();
        self.scrollbar_helper.update_state(total_items, selection_index, None);
    }

    fn get_sorted_projects(&self) -> Vec<&project::Model> {
        let mut sorted: Vec<&project::Model> = self.projects.iter().collect();

        // Sort projects hierarchically: root → parent → favorites → name
        sorted.sort_by(|a_project, b_project| {
            // First, sort by root project to keep tree structures together
            let a_root_project = self.get_root_project(a_project);
            let b_root_project = self.get_root_project(b_project);

            // Sort root projects: Inbox first, then alphabetically by name
            let root_cmp = match (a_root_project.is_inbox_project, b_root_project.is_inbox_project) {
                (true, false) => std::cmp::Ordering::Less,          // Inbox first
                (false, true) => std::cmp::Ordering::Greater,       // Inbox first
                _ => a_root_project.name.cmp(&b_root_project.name), // Both inbox or both regular, sort by name
            };

            if root_cmp != std::cmp::Ordering::Equal {
                return root_cmp;
            }

            // Same root, now sort by immediate parent to keep siblings together
            let a_parent = &a_project.parent_uuid;
            let b_parent = &b_project.parent_uuid;
            let parent_cmp = a_parent.cmp(b_parent);
            if parent_cmp != std::cmp::Ordering::Equal {
                return parent_cmp;
            }

            // Same immediate parent (siblings), sort favorites first, then by name
            match (a_project.is_favorite, b_project.is_favorite) {
                (true, false) => std::cmp::Ordering::Less, // a (favorite) comes before b (non-favorite)
                (false, true) => std::cmp::Ordering::Greater, // a (non-favorite) comes after b (favorite)
                _ => a_project.name.cmp(&b_project.name),  // Same favorite status, sort by name
            }
        });
        sorted
    }

    /// Get the root project ID (top-level parent)
    /// Since Todoist only has parent/child, root is either the project itself or its parent
    fn get_root_project_id(&self, project: &project::Model) -> Uuid {
        project.parent_uuid.unwrap_or(project.uuid)
    }

    /// Get the root project (top-level parent) - always returns from self.projects
    fn get_root_project(&self, project: &project::Model) -> &project::Model {
        let root_id = self.get_root_project_id(project);
        self.projects
            .iter()
            .find(|p| p.uuid == root_id)
            .expect("Root project should exist in projects list")
    }

    /// Convert list index to SidebarSelection
    fn index_to_selection(&self, index: usize) -> SidebarSelection {
        if let Some(item) = self.items.get(index) {
            // Try to get selection from the item
            if let Some(selection) = item.get_selection() {
                return selection;
            }
        }
        // Default to Today if index is out of bounds or item is not selectable
        SidebarSelection::Today
    }

    /// Convert SidebarSelection to list index
    fn selection_to_index(&self, selection: &SidebarSelection) -> usize {
        for (index, item) in self.items.iter().enumerate() {
            if let Some(item_selection) = item.get_selection() {
                if &item_selection == selection {
                    return index;
                }
            }
        }
        // The selection is hidden inside a collapsed group: anchor the cursor
        // on that group's header rather than jumping to the first row.
        if let Some(kind) = self.group_hiding(selection) {
            for (index, item) in self.items.iter().enumerate() {
                if matches!(item, SidebarItemType::Group { kind: item_kind, .. } if *item_kind == kind) {
                    return index;
                }
            }
        }
        // If not found, default to 0 (Inbox or Today)
        0
    }

    /// The group whose collapsed state hides `selection`, if any. The inbox
    /// renders outside the groups, so it is never hidden by either.
    fn group_hiding(&self, selection: &SidebarSelection) -> Option<GroupKind> {
        match selection {
            SidebarSelection::Label(_) if !self.labels_expanded => Some(GroupKind::Labels),
            SidebarSelection::Project(uuid)
                if !self.projects_expanded && self.projects.iter().any(|p| p.uuid == *uuid && !p.is_inbox_project) =>
            {
                Some(GroupKind::Projects)
            }
            _ => None,
        }
    }

    /// Expand the group that currently hides the active selection, keeping
    /// the invariant that the active view stays visible. Navigating to a
    /// label or project reveals its group; so does a data refresh, unless
    /// the cursor rests on a group header — the user just folded it.
    fn reveal_selection(&mut self) {
        if let Some(kind) = self.group_hiding(&self.selection) {
            match kind {
                GroupKind::Labels => self.labels_expanded = true,
                GroupKind::Projects => self.projects_expanded = true,
            }
            self.build_item_list();
        }
    }

    /// Handle mouse events
    pub fn handle_mouse(&mut self, mouse: MouseEvent, area: Rect) -> Action {
        // Check if mouse is within the sidebar area
        let is_in_area = mouse.column >= area.x
            && mouse.column < area.x + area.width
            && mouse.row >= area.y
            && mouse.row < area.y + area.height;

        if !is_in_area {
            return Action::None;
        }

        match mouse.kind {
            // Left click for selection
            MouseEventKind::Down(MouseButton::Left) => {
                if mouse.row > area.y && mouse.row < area.y + area.height - 1 {
                    let local_index = (mouse.row - area.y - 1) as usize;
                    let clicked_index = self.list_state.offset() + local_index;

                    // Guard against clicks beyond the available data
                    if clicked_index >= self.total_items() {
                        return Action::None;
                    }

                    // A group header folds on click instead of navigating.
                    let group_toggle = match self.items.get(clicked_index) {
                        Some(SidebarItemType::Group { is_expanded, .. }) => Some(!*is_expanded),
                        _ => None,
                    };
                    if let Some(expanded) = group_toggle {
                        self.list_state.select(Some(clicked_index));
                        if let Some(target) = self.fold_target_at(clicked_index) {
                            self.set_folder_expanded(target, expanded);
                        }
                        return Action::None;
                    }

                    let selection = self.index_to_selection(clicked_index);
                    self.list_state.select(Some(clicked_index));
                    Action::NavigateToSidebar(selection)
                } else {
                    Action::None
                }
            }
            // Mouse wheel for navigation (move selection like task list)
            MouseEventKind::ScrollUp => {
                let current_index = self.list_state.selected().unwrap_or(0);
                // Find previous selectable item
                for offset in 1..=self.items.len() {
                    let prev_index = if current_index >= offset {
                        current_index - offset
                    } else {
                        self.items.len() + current_index - offset
                    };
                    if let Some(item) = self.items.get(prev_index) {
                        if item.is_selectable() {
                            if let Some(selection) = item.get_selection() {
                                self.list_state.select(Some(prev_index));
                                return Action::NavigateToSidebar(selection);
                            }
                        }
                    }
                }
                Action::None
            }
            MouseEventKind::ScrollDown => {
                let current_index = self.list_state.selected().unwrap_or(0);
                // Find next selectable item
                for offset in 1..=self.items.len() {
                    let next_index = (current_index + offset) % self.items.len();
                    if let Some(item) = self.items.get(next_index) {
                        if item.is_selectable() {
                            if let Some(selection) = item.get_selection() {
                                self.list_state.select(Some(next_index));
                                return Action::NavigateToSidebar(selection);
                            }
                        }
                    }
                }
                Action::None
            }
            _ => Action::None,
        }
    }
}

impl Component for SidebarComponent {
    fn handle_key_events(&mut self, key: KeyEvent) -> Action {
        use crossterm::event::KeyModifiers;

        match key.code {
            KeyCode::Char('H') => {
                // H key: collapse/fold the folder or group under the cursor
                if let Some(current_index) = self.list_state.selected() {
                    if let Some(target) = self.fold_target_at(current_index) {
                        // Set folder to collapsed
                        self.set_folder_expanded(target, false);
                    }
                }
                Action::None
            }
            KeyCode::Char('L') => {
                // L key: expand/unfold the folder or group under the cursor
                if let Some(current_index) = self.list_state.selected() {
                    if let Some(target) = self.fold_target_at(current_index) {
                        // Set folder to expanded
                        self.set_folder_expanded(target, true);
                    }
                }
                Action::None
            }
            KeyCode::Char('A') => {
                // On a group header, 'A' creates what the group holds: a
                // project or a label. Anywhere else the key does nothing — no
                // other component answers it.
                if let Some(SidebarItemType::Group { kind, .. }) =
                    self.list_state.selected().and_then(|index| self.items.get(index))
                {
                    return match kind {
                        GroupKind::Projects => Action::ShowDialog(DialogType::ProjectCreation),
                        GroupKind::Labels => Action::ShowDialog(DialogType::LabelCreation),
                    };
                }
                Action::None
            }
            KeyCode::Char('J') | KeyCode::Down if key.modifiers.contains(KeyModifiers::SHIFT) => {
                // Move the cursor to the next stop, group headers included.
                // Landing on a header only moves the cursor: a header names no
                // view, so nothing is navigated to.
                let current_index = self.list_state.selected().unwrap_or(0);

                // Search forward for next selectable item
                for offset in 1..=self.items.len() {
                    let next_index = (current_index + offset) % self.items.len();
                    if let Some(item) = self.items.get(next_index) {
                        if item.is_selectable() {
                            self.list_state.select(Some(next_index));
                            return match item.get_selection() {
                                Some(selection) => Action::NavigateToSidebar(selection),
                                None => Action::None,
                            };
                        }
                    }
                }
                Action::None
            }
            KeyCode::Char('K') | KeyCode::Up if key.modifiers.contains(KeyModifiers::SHIFT) => {
                // Move the cursor to the previous stop, group headers included.
                let current_index = self.list_state.selected().unwrap_or(0);

                // Search backward for previous selectable item
                for offset in 1..=self.items.len() {
                    let prev_index = if current_index >= offset {
                        current_index - offset
                    } else {
                        self.items.len() + current_index - offset
                    };
                    if let Some(item) = self.items.get(prev_index) {
                        if item.is_selectable() {
                            self.list_state.select(Some(prev_index));
                            return match item.get_selection() {
                                Some(selection) => Action::NavigateToSidebar(selection),
                                None => Action::None,
                            };
                        }
                    }
                }
                Action::None
            }
            KeyCode::Up if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.scroll_up();
                Action::None
            }
            KeyCode::Down if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.scroll_down();
                Action::None
            }
            _ => Action::None,
        }
    }

    fn update(&mut self, action: Action) -> Action {
        match action {
            Action::NavigateToSidebar(selection) => {
                self.selection = selection;
                // Navigating to a row hidden inside a folded group (e.g. after
                // creating a project) reveals the group first, so the cursor
                // can anchor on the target row.
                self.reveal_selection();
                self.update_list_state();
                // Pass the action through to AppComponent for further processing
                Action::NavigateToSidebar(selection)
            }
            _ => action,
        }
    }

    fn render(&mut self, f: &mut Frame, rect: Rect) {
        // Rebuild items list to ensure it's current
        self.build_item_list();

        // Folding or a data change can shift rows under the cursor. The cursor
        // itself is NOT re-anchored to the selection here — only navigation and
        // data updates do that — so it can keep resting on a group header.
        self.clamp_cursor();

        // Render all items using their render() method. The row under the
        // cursor is the only highlighted row: the cursor can rest on a group
        // header while another entry stays the active view, and then only
        // the header is highlighted.
        let cursor = self.list_state.selected().unwrap_or(0);
        let all_items: Vec<ListItem> = self
            .items
            .iter()
            .enumerate()
            .map(|(index, item)| item.render(index == cursor, &self.theme))
            .collect();

        // Calculate areas for list and scrollbar using helper
        let total_items = all_items.len();
        let (list_area, scrollbar_area) = ScrollbarHelper::calculate_areas(rect, total_items);

        // Update scrollbar state with current position and viewport info
        let available_height = rect.height.saturating_sub(2) as usize;
        let current_position = self.list_state.selected().unwrap_or(0);
        self.scrollbar_helper
            .update_state(total_items, current_position, Some(available_height));

        let list = List::new(all_items)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .title("Navigation")
                    .title_style(Style::default().fg(self.theme.text))
                    .border_style(Style::default().fg(self.theme.border)),
            )
            .style(Style::default().fg(self.theme.text));

        f.render_stateful_widget(list, list_area, &mut self.list_state);

        // Render scrollbar using helper
        self.scrollbar_helper.render(f, scrollbar_area, self.theme.text_muted);
    }
}
