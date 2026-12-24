use crate::entities::label;
use crate::theme::Theme;
use ratatui::{
    style::{Color, Modifier, Style},
    text::Span,
};

/// Create badges with parentheses for duration
#[must_use]
pub fn create_paren_badge(text: &str) -> Span<'static> {
    Span::styled(
        format!("({text})"),
        Style::default()
            .fg(Color::Black)
            .bg(Color::LightYellow)
            .add_modifier(Modifier::BOLD),
    )
}

/// Create a label badge with custom color
#[must_use]
pub fn create_label_badge(name: &str, theme: &Theme) -> Span<'static> {
    let style = Style::default().fg(theme.label).add_modifier(Modifier::BOLD);

    Span::styled(format!("@{name}"), style)
}

/// Create task badges optimized for terminal compatibility
#[must_use]
pub fn create_task_badges(
    is_recurring: bool,
    duration: Option<&str>,
    labels: &[label::Model],
    theme: &Theme,
) -> Vec<Span<'static>> {
    let mut badges = Vec::new();

    if is_recurring {
        badges.push(Span::styled("🔄", Style::default()));
    }

    if let Some(duration) = duration {
        badges.push(create_paren_badge(duration));
    }

    for label in labels {
        badges.push(create_label_badge(&label.name, theme));
    }

    badges
}

/// The fill color of an active task's status square, by priority.
///
/// Matches Todoist's priority colors: P1 red, P2 orange, P3 blue. P4 (the
/// default) and any unknown value carry no color — the square stays an
/// uncolored outline.
#[must_use]
pub fn priority_color(priority: i32) -> Option<Color> {
    match priority {
        4 => Some(Color::Red),              // P1
        3 => Some(Color::Rgb(255, 165, 0)), // P2
        2 => Some(Color::Blue),             // P3
        _ => None,                          // P4 and unknown: uncolored
    }
}
