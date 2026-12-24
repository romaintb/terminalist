use crate::icons::{INFO, WARNING};
use crate::logger;
use crate::theme::Theme;
use crate::ui::layout::LayoutManager;
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    widgets::{Block, BorderType, Borders, Clear, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState},
    Frame,
};

/// Configuration for a scrollable message dialog
struct ScrollableDialogConfig {
    title: String,
    color: Color,
    width_percent: u16,
    height_lines: u16,
}

/// Helper function to render a scrollable message dialog with consistent styling
fn render_scrollable_message_dialog(
    f: &mut Frame,
    area: Rect,
    config: ScrollableDialogConfig,
    message: &str,
    scroll_offset: usize,
    scrollbar_state: &mut ScrollbarState,
    theme: &Theme,
) {
    let dialog_area = LayoutManager::centered_rect_lines(config.width_percent, config.height_lines, area);
    f.render_widget(Clear, dialog_area);

    // Kept terse so it survives the narrower info dialog at an 80-column terminal;
    // a truncated hint is what hides the copy key from the people who need it.
    let instructions = "'y' copy • j/k scroll • any key closes";

    let block = Block::default()
        .borders(Borders::ALL)
        .title(config.title)
        .style(Style::default().fg(config.color));

    let content_area = Rect::new(
        dialog_area.x + 1,
        dialog_area.y + 1,
        dialog_area.width.saturating_sub(2),
        dialog_area.height.saturating_sub(4),
    );

    let instructions_area = Rect::new(
        dialog_area.x + 1,
        dialog_area.y + dialog_area.height.saturating_sub(2),
        dialog_area.width.saturating_sub(2),
        1,
    );

    let lines: Vec<&str> = message.lines().collect();
    let total_lines = lines.len();
    let visible_height = content_area.height as usize;

    let message_text = if total_lines > visible_height {
        let max_scroll = total_lines.saturating_sub(visible_height);
        let clamped_offset = scroll_offset.min(max_scroll);

        *scrollbar_state = scrollbar_state
            .content_length(total_lines)
            .viewport_content_length(visible_height)
            .position(clamped_offset);

        let visible_lines: Vec<&str> = lines.iter().skip(clamped_offset).take(visible_height).copied().collect();
        visible_lines.join("\n")
    } else {
        message.to_string()
    };

    let message_paragraph = Paragraph::new(message_text)
        .style(Style::default().fg(theme.text))
        .alignment(Alignment::Left)
        .wrap(ratatui::widgets::Wrap { trim: true });

    let instructions_paragraph = Paragraph::new(instructions)
        .style(Style::default().fg(theme.border_dim))
        .alignment(Alignment::Center);

    f.render_widget(block, dialog_area);
    f.render_widget(message_paragraph, content_area);
    f.render_widget(instructions_paragraph, instructions_area);

    if total_lines > visible_height {
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(Some("↑"))
            .end_symbol(Some("↓"))
            .track_symbol(Some("│"))
            .thumb_symbol("▐")
            .style(Style::default().fg(theme.border_dim))
            .thumb_style(Style::default().fg(theme.text));

        f.render_stateful_widget(scrollbar, content_area, scrollbar_state);
    }
}

pub fn render_delete_confirmation_dialog(f: &mut Frame, area: Rect, item_type: &str, theme: &Theme) {
    let dialog_area = LayoutManager::centered_rect_lines(60, 8, area);
    f.render_widget(Clear, dialog_area);

    // Main dialog block with rounded borders and danger theme (appropriate for deletion)
    let title = format!("{WARNING} Confirm Delete");
    let main_block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .title(title)
        .title_style(Style::default().fg(theme.danger).add_modifier(Modifier::BOLD))
        .style(Style::default().fg(theme.danger));

    // Create layout for content
    let inner_area = main_block.inner(dialog_area);
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Length(2), // Confirmation message
            Constraint::Length(1), // Spacer
            Constraint::Length(1), // Instructions
        ])
        .split(inner_area);

    // Confirmation message
    let message = format!("Are you sure you want to delete this {}?", item_type);
    let message_paragraph = Paragraph::new(message)
        .style(Style::default().fg(theme.text))
        .alignment(Alignment::Center);

    // Enhanced instructions with color-coded shortcuts
    let instructions = vec![
        ("Enter", theme.danger, " Delete"),
        (" • ", theme.border_dim, ""),
        ("Esc", theme.success, " Cancel"),
    ];

    let mut instruction_text = Vec::new();
    for (key, color, desc) in instructions {
        instruction_text.push(ratatui::text::Span::styled(
            key,
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ));
        instruction_text.push(ratatui::text::Span::styled(desc, Style::default().fg(theme.border_dim)));
    }

    let instructions_paragraph =
        Paragraph::new(ratatui::text::Line::from(instruction_text)).alignment(Alignment::Center);

    // Render all components
    f.render_widget(main_block, dialog_area);
    f.render_widget(message_paragraph, chunks[0]);
    f.render_widget(instructions_paragraph, chunks[2]);
}

pub fn render_info_dialog(
    f: &mut Frame,
    area: Rect,
    message: &str,
    scroll_offset: usize,
    scrollbar_state: &mut ScrollbarState,
    theme: &Theme,
) {
    let config = ScrollableDialogConfig {
        title: format!("{INFO} Info"),
        color: theme.info_dialog,
        width_percent: 60,
        height_lines: 10,
    };
    render_scrollable_message_dialog(f, area, config, message, scroll_offset, scrollbar_state, theme);
}

pub fn render_error_dialog(
    f: &mut Frame,
    area: Rect,
    message: &str,
    scroll_offset: usize,
    scrollbar_state: &mut ScrollbarState,
    theme: &Theme,
) {
    let config = ScrollableDialogConfig {
        title: format!("{WARNING} Error"),
        color: theme.danger,
        width_percent: 70,
        height_lines: 12,
    };
    render_scrollable_message_dialog(f, area, config, message, scroll_offset, scrollbar_state, theme);
}

pub fn render_help_dialog(
    f: &mut Frame,
    area: Rect,
    scroll_offset: usize,
    scrollbar_state: &mut ScrollbarState,
    theme: &Theme,
) {
    let help_content = r"
TERMINALIST - Todoist Terminal Client
====================================

NAVIGATION
----------
Tab         Switch the keyboard focus between the sidebar and the task list
j/k, ↑/↓    Navigate the focused panel (down/up)
J/K         Navigate the sidebar without moving focus; the cursor also
            stops on the Labels and Projects group headers
PageUp/Dn   Scroll the focused panel a page; on the first/last page the
            cursor jumps to the first/last entry
Home/End    Jump to the first/last entry of the focused panel
←/→         Task list: collapse/expand the selected task's subtasks, one
            level per press (collapsed by default). Sidebar: collapse/
            expand the folder or group under the cursor
H/L         Collapse/expand the folder or group under the sidebar cursor
            (always sidebar, without moving focus)
Mouse       Click to select a panel and focus it, scroll wheel to scroll;
            clicking a Labels/Projects group header folds it
Enter       Confirm action / toggle the selected task
Esc         Close the dialog on screen, or quit if none is open

MANAGEMENT
----------
Management keys act on the focused panel:
a           Create a task (task list); on the sidebar, create a project,
            or on a Labels/Projects group header what it holds
e           Edit the selected task, or the project/label under the
            sidebar cursor
d           Delete the selected task, or the project/label under the
            sidebar cursor (with confirmation)
A/E/D       Always create/edit/delete on the sidebar without moving focus
Space       Toggle the task: complete a pending one, restore a completed
            or deleted one
p           Cycle task priority
y           Copy the selected task's content to the clipboard
t           Set task due date to today
T           Set task due date to tomorrow
w           Set task due date to next week (Monday)
W           Set task due date to next week end (Saturday)

SYNC & DATA
-----------
r           Force sync with Todoist
/           Search across all tasks
G           Open the log dialog
Ctrl+C      Quit application

GENERAL CONTROLS
----------------
?           Toggle help panel
h           Toggle help panel
b           Toggle sidebar visibility
q           Quit application

INFO & ERROR DIALOGS
--------------------
y           Copy the dialog's message to the clipboard
j/k         Scroll a message too long for the box
Any key     Close the dialog

HELP PANEL SCROLLING
--------------------
↑↓          Scroll help content up/down
Home        Jump to top of help
End         Jump to bottom of help

TASK STATUS INDICATORS
----------------------
☐          Pending task
☒          Completed task
✗          Deleted task

LAYOUT DETAILS
--------------
Left pane:  Inbox and views on top, labels and projects grouped under
            collapsible Labels and Projects headers
Right pane: Tasks for the selected sidebar entry
Focus:      Tab moves the keyboard focus; the focused panel's
            border and title are highlighted
Help:       Modal overlay with scrollable content
Sync:       Corner toast, it does not block the interface

NOTES
-----
Tasks are ordered: pending, then completed, then deleted
Labels are created in another Todoist client and arrive by sync

Press 'Esc', '?' or 'h' to close this help panel
";

    let help_area = LayoutManager::centered_rect(90, 90, area);
    f.render_widget(Clear, help_area);

    let margin_x = 2;
    let margin_y = 1;
    let help_content_area = Rect::new(
        help_area.x + margin_x,
        help_area.y + margin_y,
        help_area.width.saturating_sub(margin_x * 2),
        help_area.height.saturating_sub(margin_y * 2),
    );

    let lines: Vec<&str> = help_content.lines().collect();
    let total_lines = lines.len();
    let visible_height = help_content_area.height.saturating_sub(2) as usize;

    let max_scroll = total_lines.saturating_sub(visible_height);
    let clamped_offset = scroll_offset.min(max_scroll);

    *scrollbar_state = scrollbar_state
        .content_length(total_lines)
        .viewport_content_length(visible_height)
        .position(clamped_offset);

    let visible_lines: Vec<&str> = lines.iter().skip(clamped_offset).take(visible_height).copied().collect();

    let help_text = visible_lines.join("\n");

    let help_paragraph = Paragraph::new(help_text)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title("📖 Help - Press 'Esc', '?' or 'h' to close")
                .title_alignment(Alignment::Center),
        )
        .style(Style::default().fg(theme.text))
        .alignment(Alignment::Left);

    f.render_widget(help_paragraph, help_content_area);

    if total_lines > visible_height {
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(Some("↑"))
            .end_symbol(Some("↓"))
            .track_symbol(Some("│"))
            .thumb_symbol("▐")
            .style(Style::default().fg(theme.border_dim))
            .thumb_style(Style::default().fg(theme.text));

        f.render_stateful_widget(scrollbar, help_content_area, scrollbar_state);
    }
}

pub fn render_logs_dialog(
    f: &mut Frame,
    area: Rect,
    scroll_offset: usize,
    scrollbar_state: &mut ScrollbarState,
    theme: &Theme,
) {
    let logs_area = LayoutManager::centered_rect(90, 90, area);
    f.render_widget(Clear, logs_area);

    let margin_x = 2;
    let margin_y = 1;
    let logs_content_area = Rect::new(
        logs_area.x + margin_x,
        logs_area.y + margin_y,
        logs_area.width.saturating_sub(margin_x * 2),
        logs_area.height.saturating_sub(margin_y * 2),
    );

    let logs = logger::get_memory_logs();

    let logs_content = if logs.is_empty() {
        "No debug logs available".to_string()
    } else {
        logs.join("\n")
    };

    let lines: Vec<&str> = logs_content.lines().collect();
    let total_lines = lines.len();
    let visible_height = logs_content_area.height.saturating_sub(2) as usize;

    let max_scroll = total_lines.saturating_sub(visible_height);
    let clamped_offset = scroll_offset.min(max_scroll);

    *scrollbar_state = scrollbar_state
        .content_length(total_lines)
        .viewport_content_length(visible_height)
        .position(clamped_offset);

    let visible_lines: Vec<&str> = lines.iter().skip(clamped_offset).take(visible_height).copied().collect();

    let logs_text = visible_lines.join("\n");

    let logs_paragraph = Paragraph::new(logs_text)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title("🔍 Debug Logs - Press 'Esc', 'G' or 'q' to close")
                .title_alignment(Alignment::Center),
        )
        .style(Style::default().fg(theme.text))
        .alignment(Alignment::Left);

    f.render_widget(logs_paragraph, logs_content_area);

    if total_lines > visible_height {
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(Some("↑"))
            .end_symbol(Some("↓"))
            .track_symbol(Some("│"))
            .thumb_symbol("▐")
            .style(Style::default().fg(theme.border_dim))
            .thumb_style(Style::default().fg(theme.text));

        f.render_stateful_widget(scrollbar, logs_content_area, scrollbar_state);
    }
}
