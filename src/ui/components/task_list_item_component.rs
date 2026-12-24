use crate::config::DisplayConfig;
use crate::entities::task;
use crate::icons::{SUBTASKS_COLLAPSED, SUBTASKS_EXPANDED, TASK_COMPLETED, TASK_DELETED, TASK_PENDING, TASK_PRIORITY};
use crate::theme::Theme;
use crate::ui::components::badge::{create_task_badges, priority_color};
use crate::utils::datetime::{format_human_date, format_human_datetime};
use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::ListItem as RatatuiListItem,
};

/// Width of indentation per depth level in characters
const INDENT_WIDTH: usize = 2;

/// Trait for items that can be displayed in a task list
pub trait ListItem {
    /// Render this item as a ratatui ListItem
    fn render(&self, selected: bool, display_config: &DisplayConfig, theme: &Theme) -> RatatuiListItem<'static>;

    /// Whether this item can be selected by the user
    fn is_selectable(&self) -> bool;
}

/// Enum representing different types of items that can appear in the task list
#[derive(Debug, Clone)]
pub enum TaskListItemType {
    Task(Box<TaskItem>),
    Header(HeaderItem),
    Separator(SeparatorItem),
}

impl ListItem for TaskListItemType {
    fn render(&self, selected: bool, display_config: &DisplayConfig, theme: &Theme) -> RatatuiListItem<'static> {
        match self {
            Self::Task(item) => item.render(selected, display_config, theme),
            Self::Header(item) => item.render(selected, display_config, theme),
            Self::Separator(item) => item.render(selected, display_config, theme),
        }
    }

    fn is_selectable(&self) -> bool {
        match self {
            Self::Task(item) => item.is_selectable(),
            Self::Header(item) => item.is_selectable(),
            Self::Separator(item) => item.is_selectable(),
        }
    }
}

/// A task item component
#[derive(Debug, Clone)]
pub struct TaskItem {
    pub task: task::Model,
    pub depth: usize,
    /// Number of direct subtasks; drives the expand/collapse chevron.
    pub child_count: usize,
    /// Whether the task's own subtask list is currently shown underneath it.
    pub expanded: bool,
    pub project_name: Option<String>,
    pub labels: Vec<crate::entities::label::Model>,
}

impl TaskItem {
    pub fn new(
        task: task::Model,
        depth: usize,
        child_count: usize,
        expanded: bool,
        project_name: Option<String>,
        labels: Vec<crate::entities::label::Model>,
    ) -> Self {
        Self {
            task,
            depth,
            child_count,
            expanded,
            project_name,
            labels,
        }
    }

    fn format_due_date(&self, due_date: &str) -> String {
        // Use human-readable date formatting similar to Todoist
        format_human_date(due_date)
    }

    /// Format due datetime with time information if available
    fn format_due_datetime(&self, due_datetime: &str) -> String {
        format_human_datetime(due_datetime)
    }
}

impl TaskItem {
    /// Column range of the expand/collapse chevron slot, relative to the row's
    /// left edge. Shared by rendering and mouse hit-testing so the two never
    /// drift apart if the indent width changes.
    pub fn chevron_columns(&self) -> std::ops::Range<u16> {
        let start = (self.depth * INDENT_WIDTH) as u16;
        start..start + INDENT_WIDTH as u16
    }

    /// The styled spans of this task's row, in order: subtask indent, expand/collapse
    /// chevron, status square, task content, and the trailing project, due-date
    /// and metadata badges.
    pub fn line_spans(&self, selected: bool, display_config: &DisplayConfig, theme: &Theme) -> Vec<Span<'static>> {
        let mut line_spans = Vec::new();

        // Subtasks are indented with plain spaces, like Todoist — no tree
        // connectors: the offset alone shows the hierarchy.
        if self.depth > 0 {
            line_spans.push(Span::raw(" ".repeat(self.depth * INDENT_WIDTH)));
        }

        // Expand/collapse chevron for tasks with subtasks. Tasks without subtasks
        // keep a blank slot of the same width, so the status squares and task
        // contents line up down the whole list, like in Todoist.
        let chevron = if self.child_count > 0 {
            let arrow = if self.expanded {
                SUBTASKS_EXPANDED
            } else {
                SUBTASKS_COLLAPSED
            };
            Span::styled(format!("{arrow} "), Style::default().fg(theme.border_dim))
        } else {
            Span::raw("  ")
        };
        line_spans.push(chevron);

        // Status square with state- and priority-based styling: the fill color
        // shows an active task's priority, a cross inside marks it completed.
        let (status_icon, status_style) = if self.task.is_deleted {
            // Deleted tasks: danger color
            (TASK_DELETED, Style::default().fg(theme.danger))
        } else if self.task.is_completed {
            // Completed tasks: success color for the cross
            (TASK_COMPLETED, Style::default().fg(theme.success))
        } else if let Some(priority) = priority_color(self.task.priority) {
            // Active prioritized tasks: the square carries the priority color,
            // which stays put when the row is selected
            (TASK_PRIORITY, Style::default().fg(priority))
        } else if selected {
            // Selected P4 tasks: accent and bold
            (
                TASK_PENDING,
                Style::default().fg(theme.accent).add_modifier(Modifier::BOLD),
            )
        } else {
            // Normal P4 tasks: default text color
            (TASK_PENDING, Style::default().fg(theme.text))
        };
        line_spans.push(Span::styled(format!("{status_icon} "), status_style));

        // Task content with selection styling and deleted/completed styling
        let content_style = if self.task.is_deleted {
            // Deleted tasks: danger color with strikethrough
            Style::default().fg(theme.danger).add_modifier(Modifier::CROSSED_OUT)
        } else if self.task.is_completed {
            // Completed tasks: muted with strikethrough
            Style::default().fg(theme.text_muted).add_modifier(Modifier::CROSSED_OUT)
        } else if selected {
            // Selected active tasks: accent and bold
            Style::default().fg(theme.accent).add_modifier(Modifier::BOLD)
        } else {
            // Normal active tasks: default text color
            Style::default().fg(theme.text)
        };
        line_spans.push(Span::styled(self.task.content.clone(), content_style));

        // Project tag (resolved at item build time)
        if let Some(name) = &self.project_name {
            line_spans.push(Span::raw(" "));
            line_spans.push(Span::styled(format!("#{name}"), Style::default().fg(theme.project_tag)));
        }

        // Due date/datetime display
        if let Some(due_date) = &self.task.due_date {
            line_spans.push(Span::raw(" "));

            // Use datetime formatting if available, otherwise use date formatting
            let formatted_date = if let Some(due_datetime) = &self.task.due_datetime {
                self.format_due_datetime(due_datetime)
            } else {
                self.format_due_date(due_date)
            };

            line_spans.push(Span::styled(formatted_date, Style::default().fg(theme.due_date)));
        }

        // Metadata badges (only if configured to show)
        if display_config.show_durations || display_config.show_labels {
            let metadata_badges = create_task_badges(
                self.task.is_recurring,
                if display_config.show_durations {
                    self.task.duration.as_deref()
                } else {
                    None
                },
                if display_config.show_labels { &self.labels } else { &[] },
                theme,
            );

            for badge in metadata_badges {
                line_spans.push(Span::raw(" "));
                line_spans.push(badge);
            }
        }

        // Add description excerpt if available and configured to show
        if display_config.show_descriptions {
            if let Some(desc) = &self.task.description {
                if !desc.is_empty() {
                    // Get first line of description
                    let description_line = desc.lines().next().unwrap_or("");

                    // Add the description with separator and muted styling
                    line_spans.push(Span::raw(" - "));
                    line_spans.push(Span::styled(
                        description_line.to_string(),
                        Style::default().fg(theme.text_muted).add_modifier(Modifier::ITALIC),
                    ));
                }
            }
        }

        line_spans
    }
}

impl ListItem for TaskItem {
    fn render(&self, selected: bool, display_config: &DisplayConfig, theme: &Theme) -> RatatuiListItem<'static> {
        RatatuiListItem::new(Line::from(self.line_spans(selected, display_config, theme)))
    }

    fn is_selectable(&self) -> bool {
        true
    }
}

/// A header item component (for sections, projects, etc.)
#[derive(Debug, Clone)]
pub struct HeaderItem {
    pub text: String,
    pub indent: usize,
}

impl HeaderItem {
    pub fn new(text: String, indent: usize) -> Self {
        Self { text, indent }
    }
}

impl ListItem for HeaderItem {
    fn render(&self, _selected: bool, _display_config: &DisplayConfig, theme: &Theme) -> RatatuiListItem<'static> {
        let indent_str = " ".repeat(self.indent * INDENT_WIDTH);
        RatatuiListItem::new(Line::from(Span::styled(
            format!("{}{}", indent_str, self.text),
            Style::default().add_modifier(Modifier::BOLD).fg(theme.info),
        )))
    }

    fn is_selectable(&self) -> bool {
        false
    }
}

/// A separator item component
#[derive(Debug, Clone)]
pub struct SeparatorItem {
    pub indent: usize,
}

impl SeparatorItem {
    pub fn new(indent: usize) -> Self {
        Self { indent }
    }
}

impl ListItem for SeparatorItem {
    fn render(&self, _selected: bool, _display_config: &DisplayConfig, theme: &Theme) -> RatatuiListItem<'static> {
        let indent_str = " ".repeat(self.indent * INDENT_WIDTH);
        let separator = " ";

        RatatuiListItem::new(Line::from(Span::styled(
            format!("{}{}", indent_str, separator),
            Style::default().fg(theme.text_muted),
        )))
    }

    fn is_selectable(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::style::Color;
    use uuid::Uuid;

    fn make_task(priority: i32) -> task::Model {
        task::Model {
            uuid: Uuid::new_v4(),
            backend_uuid: Uuid::nil(),
            remote_id: "t1".to_string(),
            content: "task".to_string(),
            description: None,
            project_uuid: Uuid::new_v4(),
            section_uuid: None,
            parent_uuid: None,
            priority,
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

    fn render_spans(task: task::Model, child_count: usize, expanded: bool, selected: bool) -> Vec<Span<'static>> {
        TaskItem::new(task, 0, child_count, expanded, None, Vec::new()).line_spans(
            selected,
            &DisplayConfig::default(),
            &Theme::default(),
        )
    }

    #[test]
    fn priority_fills_the_status_square() {
        let cases = [
            (4, Color::Red),              // P1
            (3, Color::Rgb(255, 165, 0)), // P2
            (2, Color::Blue),             // P3
        ];
        for (priority, color) in cases {
            let spans = render_spans(make_task(priority), 0, false, false);
            assert_eq!(spans[1].content, "■ ");
            assert_eq!(spans[1].style, Style::default().fg(color));

            // The priority color stays put when the row is selected: selection
            // is already shown by the row highlight and the bold content.
            let spans = render_spans(make_task(priority), 0, false, true);
            assert_eq!(spans[1].style, Style::default().fg(color));
        }
    }

    #[test]
    fn p4_keeps_the_plain_outline_square() {
        let spans = render_spans(make_task(1), 0, false, false);
        assert_eq!(spans[1].content, "☐ ");
        assert_eq!(spans[1].style, Style::default().fg(Theme::default().text));

        // A selected P4 task highlights the square instead.
        let spans = render_spans(make_task(1), 0, false, true);
        assert_eq!(
            spans[1].style,
            Style::default().fg(Theme::default().accent).add_modifier(Modifier::BOLD)
        );
    }

    #[test]
    fn completed_and_deleted_keep_their_marks() {
        // The state wins over priority: a completed P1 task shows the green cross.
        let mut task = make_task(4);
        task.is_completed = true;
        let spans = render_spans(task, 0, false, false);
        assert_eq!(spans[1].content, "☒ ");
        assert_eq!(spans[1].style, Style::default().fg(Theme::default().success));

        let mut task = make_task(4);
        task.is_deleted = true;
        let spans = render_spans(task, 0, false, false);
        assert_eq!(spans[1].content, "✗ ");
        assert_eq!(spans[1].style, Style::default().fg(Theme::default().danger));
    }

    #[test]
    fn chevron_marks_parents_and_aligns_leaves() {
        let theme = Theme::default();
        let parent = render_spans(make_task(1), 2, false, false);
        let leaf = render_spans(make_task(1), 0, false, false);

        // The parent carries the chevron; the leaf keeps a blank slot of the
        // same width, so the squares line up.
        assert_eq!(parent[0].content, "▸ ");
        assert_eq!(parent[0].style, Style::default().fg(theme.border_dim));
        assert_eq!(leaf[0].content, "  ");

        // Either way, the status square and the content start at the same offset.
        assert_eq!(parent[1].content, leaf[1].content);
        assert_eq!(parent[2].content, "task");
        assert_eq!(leaf[2].content, "task");

        // An expanded parent's chevron points down.
        let expanded = render_spans(make_task(1), 2, true, false);
        assert_eq!(expanded[0].content, "▾ ");
    }

    #[test]
    fn subtask_indent_is_plain_spaces() {
        let spans_at_depth = |depth: usize| {
            TaskItem::new(make_task(1), depth, 1, false, None, Vec::new()).line_spans(
                false,
                &DisplayConfig::default(),
                &Theme::default(),
            )
        };

        // A subtask is shifted by plain spaces only — no tree connector
        // glyph — and each further level adds one more indent width.
        assert_eq!(spans_at_depth(1)[0].content, "  ");
        assert_eq!(spans_at_depth(2)[0].content, "    ");
        assert_eq!(spans_at_depth(1)[1].content, "▸ ");
        assert_eq!(spans_at_depth(1)[2].content, "☐ ");
        assert_eq!(spans_at_depth(1)[3].content, "task");

        let line: String = spans_at_depth(2).iter().map(|span| span.content.to_string()).collect();
        assert!(!line.contains('└'), "the tree connector is gone: {line}");
    }

    #[test]
    fn chevron_columns_track_the_indent() {
        let task_at_depth = |depth: usize| TaskItem::new(make_task(1), depth, 1, false, None, Vec::new());

        assert_eq!(task_at_depth(0).chevron_columns(), 0..2);
        assert_eq!(task_at_depth(1).chevron_columns(), 2..4);
        assert_eq!(task_at_depth(2).chevron_columns(), 4..6);
    }

    #[test]
    fn no_priority_flag_or_subtask_count_is_rendered() {
        let spans = render_spans(make_task(4), 3, false, false);
        let line: String = spans.iter().map(|span| span.content.to_string()).collect();
        assert!(!line.contains('⚑'), "the priority flag is gone: {line}");
        assert!(!line.contains('⚐'), "the priority flag is gone: {line}");
        assert!(!line.contains("(3)"), "the subtask count is gone: {line}");
    }
}
