//! Sidebar item abstraction for hierarchical navigation.
//!
//! This module provides a trait-based abstraction for sidebar items,
//! enabling foldable group headers and hierarchical display of projects and labels.
//! The indentation shows the hierarchy: the Labels/Projects group headers sit at
//! the top, their labels and projects one level in, subprojects one level deeper.

use crate::entities::{label, project};
use crate::icons::{INBOX, LABEL, PROJECT_FAVORITE, PROJECT_REGULAR, TODAY, TOMORROW, UPCOMING};
use crate::theme::Theme;
use crate::ui::core::SidebarSelection;
use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::ListItem,
};

/// Width of the indentation per hierarchy level, in columns. Same as the task
/// list: the offset alone shows the hierarchy, no tree connectors.
const INDENT_WIDTH: usize = 2;

/// Width of the fold slot every row reserves, in columns: a `▼ `/`▶ ` chevron
/// for foldable rows, two blank columns for the rest. Reserving it on every
/// row keeps the icons and names lined up down the whole sidebar, like the
/// task list.
const FOLD_SLOT_WIDTH: usize = 2;

/// Which sidebar group a collapsible header represents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupKind {
    Labels,
    Projects,
}

/// Types of items that can appear in the sidebar
#[derive(Clone, Debug)]
pub enum SidebarItemType {
    /// Special views (Today, Tomorrow, Upcoming)
    SpecialView { name: String, selection: SidebarSelection },
    /// Collapsible group header (Labels, Projects)
    Group { kind: GroupKind, is_expanded: bool },
    /// Project item
    Project {
        project: project::Model,
        /// Nesting depth, counting the Projects group as the top of the
        /// hierarchy: 0 for the inbox (it renders outside the group), 1 for a
        /// top-level project, 2 for a subproject.
        depth: usize,
        has_children: bool,
        is_expanded: bool,
    },
    /// Label item
    Label { label: label::Model },
}

/// Trait for sidebar items that can be rendered and navigated
pub trait SidebarItem {
    /// Render the item as a `ListItem`.
    ///
    /// `is_selected` marks the row under the cursor and is the only source of
    /// row highlighting: the cursor can rest on a group header while another
    /// entry stays the active view, and then only the header is highlighted.
    fn render<'a>(&'a self, is_selected: bool, theme: &'a Theme) -> ListItem<'a>;

    /// Whether this item can be selected (navigated to)
    fn is_selectable(&self) -> bool;

    /// Get the selection for this item (if selectable)
    fn get_selection(&self) -> Option<SidebarSelection>;
}

impl SidebarItem for SidebarItemType {
    fn render<'a>(&'a self, is_selected: bool, theme: &'a Theme) -> ListItem<'a> {
        let style = if is_selected {
            Style::default().fg(theme.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme.text)
        };

        match self {
            SidebarItemType::SpecialView { name, selection } => {
                let icon = match selection {
                    SidebarSelection::Today => TODAY,
                    SidebarSelection::Tomorrow => TOMORROW,
                    SidebarSelection::Upcoming => UPCOMING,
                    _ => "",
                };

                ListItem::new(Line::from(vec![
                    Span::raw(" ".repeat(FOLD_SLOT_WIDTH)),
                    Span::styled(format!("{icon} "), style),
                    Span::styled(name.clone(), style),
                ]))
            }

            SidebarItemType::Group { kind, is_expanded } => {
                // The header carries the icon of what it holds, so it reads
                // like a regular row and the names stay in one column.
                let arrow = if *is_expanded { "▼" } else { "▶" };
                let (icon, name) = match kind {
                    GroupKind::Labels => (LABEL, "Labels"),
                    GroupKind::Projects => (PROJECT_REGULAR, "Projects"),
                };

                ListItem::new(Line::from(vec![
                    Span::styled(format!("{arrow} "), style),
                    Span::styled(format!("{icon} "), style),
                    Span::styled(name.to_string(), style),
                ]))
            }

            SidebarItemType::Project {
                project,
                depth,
                has_children,
                is_expanded,
            } => {
                let indent = " ".repeat(depth * INDENT_WIDTH);
                let fold = if *has_children {
                    let arrow = if *is_expanded { "▼" } else { "▶" };
                    format!("{arrow} ")
                } else {
                    " ".repeat(FOLD_SLOT_WIDTH)
                };
                let icon = if project.is_inbox_project {
                    INBOX
                } else if project.is_favorite {
                    PROJECT_FAVORITE
                } else {
                    PROJECT_REGULAR
                };

                ListItem::new(Line::from(vec![
                    Span::raw(indent),
                    Span::styled(fold, style),
                    Span::styled(format!("{icon} "), style),
                    Span::styled(project.name.clone(), style),
                ]))
            }

            SidebarItemType::Label { label, .. } => {
                // Labels live inside the Labels group: one indent level below
                // the header, like top-level projects below theirs.
                ListItem::new(Line::from(vec![
                    Span::raw(" ".repeat(INDENT_WIDTH)),
                    Span::raw(" ".repeat(FOLD_SLOT_WIDTH)),
                    Span::styled(format!("{LABEL} "), style),
                    Span::styled(label.name.clone(), style),
                ]))
            }
        }
    }

    fn is_selectable(&self) -> bool {
        true
    }

    fn get_selection(&self) -> Option<SidebarSelection> {
        match self {
            SidebarItemType::SpecialView { selection, .. } => Some(*selection),
            // A group header names no view: the cursor can rest on it, but
            // navigating to it changes nothing.
            SidebarItemType::Group { .. } => None,
            SidebarItemType::Project { project, .. } => Some(SidebarSelection::Project(project.uuid)),
            SidebarItemType::Label { label, .. } => Some(SidebarSelection::Label(label.uuid)),
        }
    }
}
