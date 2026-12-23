//! Sidebar item abstraction for hierarchical navigation.
//!
//! This module provides a trait-based abstraction for sidebar items,
//! enabling foldable account folders and hierarchical display of projects and labels.

use crate::entities::{label, project};
use crate::icons::{LABEL, PROJECT_FAVORITE, PROJECT_REGULAR, TODAY, TOMORROW, UPCOMING};
use crate::theme::Theme;
use crate::ui::core::SidebarSelection;
use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::ListItem,
};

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
        depth: usize,
        is_last_sibling: bool,
        has_children: bool,
        is_expanded: bool,
    },
    /// Label item
    Label { label: label::Model },
}

/// Trait for sidebar items that can be rendered and navigated
pub trait SidebarItem {
    /// Render the item as a ListItem with appropriate styling
    fn render<'a>(
        &'a self,
        current_selection: &'a SidebarSelection,
        is_selected: bool,
        theme: &'a Theme,
    ) -> ListItem<'a>;

    /// Whether this item can be selected (navigated to)
    fn is_selectable(&self) -> bool;

    /// Get the selection for this item (if selectable)
    fn get_selection(&self) -> Option<SidebarSelection>;
}

impl SidebarItem for SidebarItemType {
    fn render<'a>(
        &'a self,
        current_selection: &'a SidebarSelection,
        is_selected: bool,
        theme: &'a Theme,
    ) -> ListItem<'a> {
        match self {
            SidebarItemType::SpecialView { name, selection } => {
                let is_selected = current_selection == selection;
                let style = if is_selected {
                    Style::default().fg(theme.accent).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(theme.text)
                };

                let icon = match selection {
                    SidebarSelection::Today => TODAY,
                    SidebarSelection::Tomorrow => TOMORROW,
                    SidebarSelection::Upcoming => UPCOMING,
                    _ => "",
                };

                ListItem::new(Line::from(vec![
                    Span::styled(icon.to_string(), style),
                    Span::styled(name.clone(), style),
                ]))
            }

            SidebarItemType::Group { kind, is_expanded } => {
                // A group header is the only item styled by the cursor rather than by
                // the selection: it names no view, so nothing else can highlight it.
                let style = if is_selected {
                    Style::default().fg(theme.accent).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(theme.text_muted)
                };

                let arrow = if *is_expanded { "▼ " } else { "▶ " };
                let name = match kind {
                    GroupKind::Labels => "Labels",
                    GroupKind::Projects => "Projects",
                };

                ListItem::new(Line::from(vec![
                    Span::styled(arrow.to_string(), style),
                    Span::styled(name.to_string(), style),
                ]))
            }

            SidebarItemType::Project {
                project,
                depth,
                is_last_sibling,
                has_children,
                is_expanded,
                ..
            } => {
                let is_selected = matches!(current_selection, SidebarSelection::Project(uuid) if *uuid == project.uuid);
                let style = if is_selected {
                    Style::default().fg(theme.accent).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(theme.text)
                };

                let tree_prefix = if *depth > 0 {
                    if *is_last_sibling {
                        "└─"
                    } else {
                        "├─"
                    }
                } else {
                    ""
                };

                let icon = if project.is_favorite {
                    PROJECT_FAVORITE
                } else {
                    PROJECT_REGULAR
                };

                let mut spans = vec![];

                // Add fold arrow if project has children
                if *has_children {
                    let arrow = if *is_expanded { "▼ " } else { "▶ " };
                    spans.push(Span::styled(arrow, style));
                }

                if !tree_prefix.is_empty() {
                    spans.push(Span::styled(tree_prefix, Style::default().fg(theme.text_muted)));
                }
                spans.push(Span::styled(icon.to_string(), style));
                spans.push(Span::styled(project.name.clone(), style));

                ListItem::new(Line::from(spans))
            }

            SidebarItemType::Label { label, .. } => {
                let is_selected = matches!(
                    current_selection,
                    SidebarSelection::Label(uuid) if *uuid == label.uuid
                );
                let style = if is_selected {
                    Style::default().fg(theme.accent).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(theme.text)
                };

                ListItem::new(Line::from(vec![
                    Span::styled(LABEL, style),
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
