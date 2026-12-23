//! Sidebar navigation component for the Terminalist application.
//!
//! This component provides the main navigation interface, allowing users to switch
//! between different views (Today, Tomorrow, Upcoming) and browse projects and labels.
//! It handles keyboard and mouse navigation with proper visual feedback.

use crate::entities::{label, project};
use crate::theme::Theme;
use crate::ui::components::scrollbar_helper::ScrollbarHelper;
use crate::ui::components::sidebar_item_component::{GroupKind, SidebarItem, SidebarItemType};
use crate::ui::core::SidebarSelection;
use crate::ui::core::{
    actions::{Action, DialogType},
    Component,
};
use crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use log::info;
use ratatui::{
    layout::Rect,
    style::Style,
    widgets::{Block, BorderType, Borders, List, ListItem, ListState},
    Frame,
};
use std::collections::HashMap;
use uuid::Uuid;

/// What the sidebar is pointing at, resolved to the item itself. Both 'd' and 'e'
/// need the same five-way answer and differ only in what they do with it.
enum Selected<'a> {
    Project(&'a project::Model),
    Label(&'a label::Model),
    /// A built-in view, named as it appears in "Cannot delete the {} view".
    View(&'static str),
    /// A project or label slot whose index no longer resolves. Names which one.
    Missing(&'static str),
}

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
    /// Height of the scrollable sidebar area in rows, refreshed on every render.
    /// The paging keys use it to scroll by exactly one viewport.
    viewport_height: usize,
    /// Whether the sidebar currently owns the keyboard. Synced from `AppComponent`
    /// on every event; the focused panel draws an accent border.
    focused: bool,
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
            viewport_height: 0,
            focused: false,
            theme: Theme::default(),
        }
    }

    pub fn update_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    /// Whether the sidebar currently owns the keyboard.
    pub fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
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

    /// What the sidebar selection points at, resolved against the loaded data.
    /// A selection naming something the last sync dropped reads as `Missing`.
    fn selected(&self) -> Selected<'_> {
        match &self.selection {
            SidebarSelection::Today => Selected::View("Today"),
            SidebarSelection::Tomorrow => Selected::View("Tomorrow"),
            SidebarSelection::Upcoming => Selected::View("Upcoming"),
            SidebarSelection::Project(uuid) => match self.projects.iter().find(|p| p.uuid == *uuid) {
                Some(project) => Selected::Project(project),
                None => Selected::Missing("project"),
            },
            SidebarSelection::Label(uuid) => match self.labels.iter().find(|l| l.uuid == *uuid) {
                Some(label) => Selected::Label(label),
                None => Selected::Missing("label"),
            },
        }
    }

    /// The navigation selection of the item at `index`, if it is selectable.
    fn selection_at(&self, index: usize) -> Option<SidebarSelection> {
        let item = self.items.get(index)?;
        if !item.is_selectable() {
            return None;
        }
        item.get_selection()
    }

    /// Move the cursor to the next selectable item, wrapping around.
    fn select_next(&mut self) -> Action {
        let current_index = self.list_state.selected().unwrap_or(0);
        for offset in 1..=self.items.len() {
            let next_index = (current_index + offset) % self.items.len();
            if let Some(selection) = self.selection_at(next_index) {
                self.list_state.select(Some(next_index));
                return Action::NavigateToSidebar(selection);
            }
        }
        Action::None
    }

    /// Move the cursor to the previous selectable item, wrapping around.
    fn select_previous(&mut self) -> Action {
        let current_index = self.list_state.selected().unwrap_or(0);
        for offset in 1..=self.items.len() {
            let prev_index = if current_index >= offset {
                current_index - offset
            } else {
                self.items.len() + current_index - offset
            };
            if let Some(selection) = self.selection_at(prev_index) {
                self.list_state.select(Some(prev_index));
                return Action::NavigateToSidebar(selection);
            }
        }
        Action::None
    }

    /// Select the first selectable entry.
    fn select_first(&mut self) -> Action {
        let index = self.items.iter().position(|item| item.is_selectable());
        index.map_or(Action::None, |index| self.select_at(index, None))
    }

    /// Select the last selectable entry.
    fn select_last(&mut self) -> Action {
        let index = self.items.iter().rposition(|item| item.is_selectable());
        index.map_or(Action::None, |index| self.select_at(index, None))
    }

    /// Select the selectable entry closest to `target`, searching outward from it.
    ///
    /// Equidistant candidates resolve in favour of the `prefer_after` side (the
    /// direction the list is paging towards), so the cursor never drifts against
    /// the paging direction.
    fn select_nearest(&mut self, target: usize, prefer_after: bool, new_offset: usize) -> Action {
        let len = self.items.len();
        for distance in 0..len {
            let before = target.checked_sub(distance);
            let after = target.checked_add(distance);
            let (first, second) = if prefer_after { (after, before) } else { (before, after) };
            for candidate in [first, second].into_iter().flatten() {
                if candidate < len && self.items[candidate].is_selectable() {
                    return self.select_at(candidate, Some(new_offset));
                }
            }
        }
        Action::None
    }

    /// Move the cursor to `index` and navigate to it, pinning the viewport to
    /// `new_offset` when the call is paging the list.
    ///
    /// The cursor always moves, even onto a group header: a header is
    /// selectable (it can hold the cursor) but names no view, so it
    /// navigates to nothing — same as landing on one via `J`/`K`.
    fn select_at(&mut self, index: usize, new_offset: Option<usize>) -> Action {
        if index >= self.items.len() || !self.items[index].is_selectable() {
            return Action::None;
        }
        self.list_state.select(Some(index));
        if let Some(offset) = new_offset {
            *self.list_state.offset_mut() = offset;
        }
        match self.selection_at(index) {
            Some(selection) => Action::NavigateToSidebar(selection),
            None => Action::None,
        }
    }

    /// Scroll the sidebar one viewport page up (PageUp).
    ///
    /// The cursor stays on its screen row while the list scrolls under it; once
    /// the first page is reached, further paging moves the cursor to the first
    /// selectable entry instead.
    fn page_up(&mut self) -> Action {
        let total = self.total_items();
        if total == 0 {
            return Action::None;
        }

        let viewport_height = self.viewport_height;
        let offset = self.list_state.offset();
        // Clamp so a stale offset (e.g. after the list shrank) cannot page past the end.
        let max_offset = total.saturating_sub(viewport_height);
        let new_offset = offset.saturating_sub(viewport_height).min(max_offset);

        if new_offset == offset {
            // Already on the first page (or the viewport is not known yet):
            // move the cursor to the first selectable entry.
            return self.select_first();
        }

        // Keep the cursor on its screen row, snapping to the closest selectable
        // entry when the target row is not selectable.
        let screen_row = self.list_state.selected().unwrap_or(0).saturating_sub(offset);
        let target = (new_offset + screen_row).min(total - 1);
        self.select_nearest(target, false, new_offset)
    }

    /// Scroll the sidebar one viewport page down (PageDown).
    ///
    /// The cursor stays on its screen row while the list scrolls under it; once
    /// the last page is reached, further paging moves the cursor to the last
    /// selectable entry instead.
    fn page_down(&mut self) -> Action {
        let total = self.total_items();
        if total == 0 {
            return Action::None;
        }

        let viewport_height = self.viewport_height;
        let offset = self.list_state.offset();
        let max_offset = total.saturating_sub(viewport_height);
        let new_offset = offset.saturating_add(viewport_height).min(max_offset);

        if new_offset == offset {
            // Already on the last page (or the viewport is not known yet):
            // move the cursor to the last selectable entry.
            return self.select_last();
        }

        // Keep the cursor on its screen row, snapping to the closest selectable
        // entry when the target row is not selectable.
        let screen_row = self.list_state.selected().unwrap_or(0).saturating_sub(offset);
        let target = (new_offset + screen_row).min(total - 1);
        self.select_nearest(target, true, new_offset)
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
            MouseEventKind::ScrollUp => self.select_previous(),
            MouseEventKind::ScrollDown => self.select_next(),
            _ => Action::None,
        }
    }
}

impl Component for SidebarComponent {
    fn handle_key_events(&mut self, key: KeyEvent) -> Action {
        use crossterm::event::KeyModifiers;

        // Legacy uppercase sidebar shortcuts always act on the sidebar, even when
        // the task list owns the keyboard, and never move focus. Other keys stay
        // strict-focus gated, falling through to the task list and global bindings.
        let legacy_sidebar_key = matches!(key.code, KeyCode::Char('J' | 'K' | 'H' | 'L' | 'A' | 'E' | 'D'));
        if !self.focused && !legacy_sidebar_key {
            return Action::None;
        }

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
            // Ctrl+arrows scroll the viewport without moving the selection.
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
            KeyCode::Char('J') => self.select_next(),
            KeyCode::Char('K') => self.select_previous(),
            KeyCode::Char('j') | KeyCode::Down => self.select_next(),
            KeyCode::Char('k') | KeyCode::Up => self.select_previous(),
            KeyCode::PageUp => self.page_up(),
            KeyCode::PageDown => self.page_down(),
            KeyCode::Home => self.select_first(),
            KeyCode::End => self.select_last(),
            // On a group header, 'a'/'A' creates what the group holds: a project
            // or a label. Anywhere else it always creates a project: views and
            // labels have nothing else to create, and label creation has no
            // key entry of its own outside a header.
            KeyCode::Char('a' | 'A') => {
                if let Some(SidebarItemType::Group { kind, .. }) =
                    self.list_state.selected().and_then(|index| self.items.get(index))
                {
                    return match kind {
                        GroupKind::Projects => Action::ShowDialog(DialogType::ProjectCreation),
                        GroupKind::Labels => Action::ShowDialog(DialogType::LabelCreation),
                    };
                }
                info!("Sidebar key: 'a' - opening project creation dialog");
                Action::ShowDialog(DialogType::ProjectCreation)
            }
            KeyCode::Char('e' | 'E') => match self.selected() {
                Selected::Project(project) => {
                    info!(
                        "Sidebar key: 'e' - editing project '{}' (ID: {})",
                        project.name, project.uuid
                    );
                    Action::ShowDialog(DialogType::ProjectEdit {
                        project_uuid: project.uuid,
                        name: project.name.clone(),
                    })
                }
                Selected::Label(label) => {
                    info!("Sidebar key: 'e' - editing label '{}' (ID: {})", label.name, label.uuid);
                    Action::ShowDialog(DialogType::LabelEdit {
                        label_uuid: label.uuid,
                        name: label.name.clone(),
                    })
                }
                Selected::View(view) => {
                    info!("Sidebar key: 'e' - cannot edit {} view", view);
                    Action::ShowDialog(DialogType::Info(format!("Cannot edit the {view} view")))
                }
                Selected::Missing(kind) => {
                    info!("Sidebar key: 'e' - no {} selected (invalid index)", kind);
                    Action::ShowDialog(DialogType::Error(format!("No {kind} selected to edit")))
                }
            },
            KeyCode::Char('d' | 'D') => match self.selected() {
                Selected::Project(project) => {
                    info!(
                        "Sidebar key: 'd' - deleting project '{}' (ID: {})",
                        project.name, project.uuid
                    );
                    Action::ShowDialog(DialogType::DeleteConfirmation {
                        item_type: "project".to_string(),
                        item_uuid: project.uuid,
                    })
                }
                Selected::Label(label) => {
                    info!(
                        "Sidebar key: 'd' - deleting label '{}' (ID: {})",
                        label.name, label.uuid
                    );
                    Action::ShowDialog(DialogType::DeleteConfirmation {
                        item_type: "label".to_string(),
                        item_uuid: label.uuid,
                    })
                }
                Selected::View(view) => {
                    info!("Sidebar key: 'd' - cannot delete {} view", view);
                    Action::ShowDialog(DialogType::Info(format!("Cannot delete the {view} view")))
                }
                Selected::Missing(kind) => {
                    info!("Sidebar key: 'd' - no {} selected (invalid index)", kind);
                    Action::ShowDialog(DialogType::Error(format!("No {kind} selected to delete")))
                }
            },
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
        self.viewport_height = available_height;
        let current_position = self.list_state.selected().unwrap_or(0);
        self.scrollbar_helper
            .update_state(total_items, current_position, Some(available_height));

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

        let list = List::new(all_items)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .title("Navigation")
                    .title_style(title_style)
                    .border_style(border_style),
            )
            .style(Style::default().fg(self.theme.text));

        f.render_stateful_widget(list, list_area, &mut self.list_state);

        // Render scrollbar using helper
        self.scrollbar_helper.render(f, scrollbar_area, self.theme.text_muted);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyModifiers;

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

    fn sidebar_with(projects: Vec<project::Model>, labels: Vec<label::Model>) -> SidebarComponent {
        let mut sidebar = SidebarComponent::new();
        sidebar.update_data(projects, labels);
        sidebar.set_focused(true);
        sidebar
    }

    fn press(sidebar: &mut SidebarComponent, code: KeyCode) -> Action {
        sidebar.handle_key_events(KeyEvent::new(code, KeyModifiers::NONE))
    }

    #[test]
    fn keys_are_ignored_without_focus() {
        let mut sidebar = sidebar_with(vec![project_model("Alpha")], Vec::new());
        sidebar.set_focused(false);

        for code in [
            KeyCode::Char('j'),
            KeyCode::Char('k'),
            KeyCode::Char('a'),
            KeyCode::Char('e'),
            KeyCode::Char('d'),
            KeyCode::PageDown,
            KeyCode::Home,
            KeyCode::End,
        ] {
            assert!(
                matches!(press(&mut sidebar, code), Action::None),
                "{code:?} should be ignored while the sidebar has no focus"
            );
        }
        assert_eq!(sidebar.list_state.selected(), Some(0), "the cursor must not move");
    }

    #[test]
    fn legacy_uppercase_keys_work_without_focus() {
        let alpha = project_model("Alpha");
        let errand = label_model("Errand");
        let mut sidebar = sidebar_with(vec![alpha.clone()], vec![errand.clone()]);
        sidebar.set_focused(false);

        // J/K navigate the sidebar even while the task list owns the keyboard.
        assert!(matches!(
            press(&mut sidebar, KeyCode::Char('J')),
            Action::NavigateToSidebar(SidebarSelection::Tomorrow)
        ));
        assert!(matches!(
            press(&mut sidebar, KeyCode::Char('K')),
            Action::NavigateToSidebar(SidebarSelection::Today)
        ));

        // A/E/D manage the sidebar selection without needing focus first.
        assert!(matches!(
            press(&mut sidebar, KeyCode::Char('A')),
            Action::ShowDialog(DialogType::ProjectCreation)
        ));
        sidebar.selection = SidebarSelection::Project(alpha.uuid);
        assert!(matches!(
            press(&mut sidebar, KeyCode::Char('E')),
            Action::ShowDialog(DialogType::ProjectEdit { project_uuid, .. }) if project_uuid == alpha.uuid
        ));
        assert!(matches!(
            press(&mut sidebar, KeyCode::Char('D')),
            Action::ShowDialog(DialogType::DeleteConfirmation { item_type, item_uuid })
                if item_type == "project" && item_uuid == alpha.uuid
        ));
        sidebar.selection = SidebarSelection::Label(errand.uuid);
        assert!(matches!(
            press(&mut sidebar, KeyCode::Char('E')),
            Action::ShowDialog(DialogType::LabelEdit { label_uuid, .. }) if label_uuid == errand.uuid
        ));
        assert!(matches!(
            press(&mut sidebar, KeyCode::Char('D')),
            Action::ShowDialog(DialogType::DeleteConfirmation { item_type, item_uuid })
                if item_type == "label" && item_uuid == errand.uuid
        ));
    }

    #[test]
    fn j_and_k_move_the_selection() {
        let mut sidebar = sidebar_with(vec![project_model("Alpha"), project_model("Beta")], Vec::new());

        // Items in display order: Today, Tomorrow, Upcoming, Alpha, Beta.
        assert!(matches!(
            press(&mut sidebar, KeyCode::Char('j')),
            Action::NavigateToSidebar(SidebarSelection::Tomorrow)
        ));
        assert!(matches!(
            press(&mut sidebar, KeyCode::Down),
            Action::NavigateToSidebar(SidebarSelection::Upcoming)
        ));
        assert!(matches!(
            press(&mut sidebar, KeyCode::Up),
            Action::NavigateToSidebar(SidebarSelection::Tomorrow)
        ));
        assert!(matches!(
            press(&mut sidebar, KeyCode::Char('k')),
            Action::NavigateToSidebar(SidebarSelection::Today)
        ));
    }

    #[test]
    fn page_keys_keep_the_cursor_on_its_screen_row() {
        let projects: Vec<project::Model> = (0..20).map(|i| project_model(&format!("P{i:02}"))).collect();
        let last_uuid = projects[19].uuid;
        let mut sidebar = sidebar_with(projects, Vec::new());
        // The Projects group starts folded; expand it so paging has something
        // to page through.
        sidebar.projects_expanded = true;
        sidebar.build_item_list();
        sidebar.viewport_height = 5;

        // 3 views + Labels header + Projects header + 20 projects = 25 rows.
        // The cursor starts on Today (row 0).
        assert!(matches!(
            press(&mut sidebar, KeyCode::PageDown),
            Action::NavigateToSidebar(_)
        ));
        assert_eq!(sidebar.list_state.offset(), 5);
        assert_eq!(
            sidebar.list_state.selected(),
            Some(5),
            "the cursor stays on its screen row"
        );

        press(&mut sidebar, KeyCode::PageDown);
        assert_eq!(sidebar.list_state.offset(), 10);
        assert_eq!(sidebar.list_state.selected(), Some(10));

        // The last full page starts at offset 20; scrolling clamps to it.
        press(&mut sidebar, KeyCode::PageDown);
        assert_eq!(sidebar.list_state.offset(), 15);
        press(&mut sidebar, KeyCode::PageDown);
        assert_eq!(sidebar.list_state.offset(), 20);
        assert_eq!(sidebar.list_state.selected(), Some(20));

        // Paging on the last page moves the cursor to the last entry instead.
        press(&mut sidebar, KeyCode::PageDown);
        assert_eq!(sidebar.list_state.offset(), 20);
        assert_eq!(sidebar.list_state.selected(), Some(24));
        assert!(matches!(
            sidebar.selection_at(24),
            Some(SidebarSelection::Project(uuid)) if uuid == last_uuid
        ));

        // Paging back up keeps the cursor on its screen row (row 4).
        assert!(matches!(
            press(&mut sidebar, KeyCode::PageUp),
            Action::NavigateToSidebar(_)
        ));
        assert_eq!(sidebar.list_state.offset(), 15);
        assert_eq!(sidebar.list_state.selected(), Some(19));

        press(&mut sidebar, KeyCode::PageUp);
        assert_eq!(sidebar.list_state.offset(), 10);
        press(&mut sidebar, KeyCode::PageUp);
        assert_eq!(sidebar.list_state.offset(), 5);
        press(&mut sidebar, KeyCode::PageUp);
        // Reaching the first page still keeps the cursor on its screen row...
        assert_eq!(sidebar.list_state.offset(), 0);
        assert_eq!(sidebar.list_state.selected(), Some(4));
        // ...only further paging on it moves the cursor to Today.
        press(&mut sidebar, KeyCode::PageUp);
        assert_eq!(sidebar.list_state.selected(), Some(0));
    }

    #[test]
    fn page_keys_jump_to_ends_when_the_list_fits_one_screen() {
        let mut sidebar = sidebar_with(vec![project_model("Alpha")], Vec::new());
        // The Projects group starts folded; expand it so the project is a
        // selectable entry.
        sidebar.projects_expanded = true;
        sidebar.build_item_list();
        sidebar.viewport_height = 10;

        // 6 items (3 views + Labels header + Projects header + 1 project) fit
        // one screen: paging lands on the first/last entry.
        press(&mut sidebar, KeyCode::PageDown);
        assert_eq!(sidebar.list_state.selected(), Some(5));
        press(&mut sidebar, KeyCode::PageUp);
        assert_eq!(sidebar.list_state.selected(), Some(0));
    }

    #[test]
    fn home_and_end_jump_to_the_first_and_last_entry() {
        let projects: Vec<project::Model> = (0..10).map(|i| project_model(&format!("P{i:02}"))).collect();
        let last_uuid = projects[9].uuid;
        let mut sidebar = sidebar_with(projects, Vec::new());
        // The Projects group starts folded; expand it so the last project is
        // a selectable entry.
        sidebar.projects_expanded = true;
        sidebar.build_item_list();

        // 3 views + Labels header + Projects header + 10 projects = 15 rows.
        assert!(matches!(
            press(&mut sidebar, KeyCode::End),
            Action::NavigateToSidebar(SidebarSelection::Project(uuid)) if uuid == last_uuid
        ));
        assert_eq!(sidebar.list_state.selected(), Some(14));

        assert!(matches!(
            press(&mut sidebar, KeyCode::Home),
            Action::NavigateToSidebar(SidebarSelection::Today)
        ));
        assert_eq!(sidebar.list_state.selected(), Some(0));
    }

    #[test]
    fn h_and_l_collapse_and_expand_folders() {
        let parent = project_model("Parent");
        let mut child = project_model("Child");
        child.parent_uuid = Some(parent.uuid);
        let mut sidebar = sidebar_with(vec![parent, child], Vec::new());
        sidebar.set_focused(false);
        // The Projects group starts folded; expand it so the parent project
        // is a visible row.
        sidebar.projects_expanded = true;
        sidebar.build_item_list();

        // Cursor on the parent: 3 views + Labels header + Projects header = index 5.
        sidebar.list_state.select(Some(5));
        press(&mut sidebar, KeyCode::Char('H'));
        assert_eq!(
            sidebar.items.len(),
            6,
            "the child is hidden while the folder is collapsed"
        );

        press(&mut sidebar, KeyCode::Char('L'));
        assert_eq!(sidebar.items.len(), 7, "the child is back once the folder is expanded");
    }

    #[test]
    fn a_always_opens_project_creation() {
        let alpha = project_model("Alpha");
        let errand = label_model("Errand");
        let mut sidebar = sidebar_with(vec![alpha.clone()], vec![errand.clone()]);

        // From a view, from a project and from a label: always the project dialog.
        for selection in [
            SidebarSelection::Today,
            SidebarSelection::Project(alpha.uuid),
            SidebarSelection::Label(errand.uuid),
        ] {
            sidebar.selection = selection;
            assert!(
                matches!(
                    press(&mut sidebar, KeyCode::Char('a')),
                    Action::ShowDialog(DialogType::ProjectCreation)
                ),
                "'a' must open project creation from {selection:?}"
            );
        }
    }

    #[test]
    fn e_and_d_act_on_the_project_or_label_under_the_cursor() {
        let alpha = project_model("Alpha");
        let errand = label_model("Errand");
        let mut sidebar = sidebar_with(vec![alpha.clone()], vec![errand.clone()]);

        sidebar.selection = SidebarSelection::Project(alpha.uuid);
        assert!(matches!(
            press(&mut sidebar, KeyCode::Char('e')),
            Action::ShowDialog(DialogType::ProjectEdit { project_uuid, .. }) if project_uuid == alpha.uuid
        ));
        assert!(matches!(
            press(&mut sidebar, KeyCode::Char('d')),
            Action::ShowDialog(DialogType::DeleteConfirmation { item_type, item_uuid })
                if item_type == "project" && item_uuid == alpha.uuid
        ));

        sidebar.selection = SidebarSelection::Label(errand.uuid);
        assert!(matches!(
            press(&mut sidebar, KeyCode::Char('e')),
            Action::ShowDialog(DialogType::LabelEdit { label_uuid, .. }) if label_uuid == errand.uuid
        ));
        assert!(matches!(
            press(&mut sidebar, KeyCode::Char('d')),
            Action::ShowDialog(DialogType::DeleteConfirmation { item_type, item_uuid })
                if item_type == "label" && item_uuid == errand.uuid
        ));
    }

    #[test]
    fn e_and_d_on_a_view_explain_themselves() {
        let mut sidebar = sidebar_with(Vec::new(), Vec::new());

        sidebar.selection = SidebarSelection::Today;
        assert!(matches!(
            press(&mut sidebar, KeyCode::Char('e')),
            Action::ShowDialog(DialogType::Info(message)) if message == "Cannot edit the Today view"
        ));
        assert!(matches!(
            press(&mut sidebar, KeyCode::Char('d')),
            Action::ShowDialog(DialogType::Info(message)) if message == "Cannot delete the Today view"
        ));
    }

    #[test]
    fn e_and_d_on_a_missing_selection_report_an_error() {
        let mut sidebar = sidebar_with(Vec::new(), Vec::new());

        // A project deleted from another client leaves the selection dangling.
        sidebar.selection = SidebarSelection::Project(Uuid::new_v4());
        assert!(matches!(
            press(&mut sidebar, KeyCode::Char('e')),
            Action::ShowDialog(DialogType::Error(message)) if message == "No project selected to edit"
        ));
        assert!(matches!(
            press(&mut sidebar, KeyCode::Char('d')),
            Action::ShowDialog(DialogType::Error(message)) if message == "No project selected to delete"
        ));
    }
}
