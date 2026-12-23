use super::common::{self, shortcuts};
use crate::entities::project;
use crate::theme::Theme;
use crate::ui::layout::LayoutManager;
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    widgets::Clear,
    Frame,
};

#[allow(clippy::too_many_arguments)]
pub fn render_task_dialog(
    f: &mut Frame,
    area: Rect,
    input_buffer: &str,
    cursor_position: usize,
    task_projects: &[&project::Model],
    selected_project_index: Option<usize>,
    is_editing: bool,
    theme: &Theme,
) {
    let title = if is_editing { "Edit Task" } else { "New Task" };
    let dialog_area = LayoutManager::centered_rect_lines(65, 12, area);
    f.render_widget(Clear, dialog_area);

    let main_block = common::create_dialog_block(title, theme.info);

    // Create layout for content
    let inner_area = main_block.inner(dialog_area);
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Length(4), // Task content input field (borders + content)
            Constraint::Length(4), // Project selection field (borders + content)
            Constraint::Length(1), // Spacer
            Constraint::Length(1), // Instructions
        ])
        .split(inner_area);

    let input_paragraph = common::create_input_paragraph(input_buffer, cursor_position, "Task Content", theme);

    // Project selection field
    let project_name = match selected_project_index {
        None => "None (Inbox)".to_string(),
        Some(index) => {
            if index < task_projects.len() {
                task_projects[index].name.clone()
            } else {
                "None (Inbox)".to_string()
            }
        }
    };

    let project_paragraph = common::create_selection_paragraph(project_name, "Project", theme);

    // Instructions based on mode
    let action = if is_editing {
        ("Enter", theme.success, " Save Task")
    } else {
        ("Enter", theme.success, " Create Task")
    };

    let instructions = [
        action,
        shortcuts::separator(theme),
        shortcuts::tab_select(theme),
        (" Project", theme.border_dim, ""),
        shortcuts::separator(theme),
        shortcuts::esc_cancel(theme),
    ];
    let instructions_paragraph = common::create_instructions_paragraph(&instructions, theme);

    // Render all components
    f.render_widget(main_block, dialog_area);
    f.render_widget(input_paragraph, chunks[0]);
    f.render_widget(project_paragraph, chunks[1]);
    f.render_widget(instructions_paragraph, chunks[3]);

    // Set terminal cursor position
    f.set_cursor_position((chunks[0].x + 1 + cursor_position as u16, chunks[0].y + 1));
}

pub fn render_due_date_dialog(
    f: &mut Frame,
    area: Rect,
    input_buffer: &str,
    cursor_position: usize,
    error: Option<&str>,
    theme: &Theme,
) {
    let dialog_area = LayoutManager::centered_rect_lines(55, 10, area);
    f.render_widget(Clear, dialog_area);

    let main_block = common::create_dialog_block("Set Due Date", theme.info);
    let inner_area = main_block.inner(dialog_area);
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Length(4), // Input field (borders + content)
            Constraint::Length(1), // Error or format hint
            Constraint::Length(1), // Instructions
        ])
        .split(inner_area);

    let input_paragraph = common::create_input_paragraph(input_buffer, cursor_position, "Due Date (YYYY-MM-DD)", theme);

    let message = error.unwrap_or("YYYY-MM-DD");
    let message_color = if error.is_some() {
        theme.danger
    } else {
        theme.border_dim
    };
    let message_paragraph =
        ratatui::widgets::Paragraph::new(message).style(ratatui::style::Style::default().fg(message_color));

    let instructions = [
        ("Enter", theme.success, " Set Date"),
        shortcuts::separator(theme),
        shortcuts::esc_cancel(theme),
    ];
    let instructions_paragraph = common::create_instructions_paragraph(&instructions, theme);

    f.render_widget(main_block, dialog_area);
    f.render_widget(input_paragraph, chunks[0]);
    f.render_widget(message_paragraph, chunks[1]);
    f.render_widget(instructions_paragraph, chunks[2]);

    let base_x = chunks[0].x.saturating_add(1);
    let cursor_u16 = u16::try_from(cursor_position).unwrap_or(u16::MAX.saturating_sub(base_x));
    f.set_cursor_position((base_x.saturating_add(cursor_u16), chunks[0].y.saturating_add(1)));
}
