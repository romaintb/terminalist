# Keyboard Shortcuts

This document lists all available keyboard shortcuts and TUI controls.

## Panel Focus

The interface has two panels: the sidebar (views, projects, labels) and the task list. One of them owns the keyboard at any time; its border and title are highlighted in the accent colour.

- **`Tab`** / **`Shift+Tab`** Switch the keyboard focus between the sidebar and the task list
- Panel keys (navigation and management) act on the focused panel only, except the legacy uppercase sidebar shortcuts (`J`/`K`, `H`/`L`, `A`/`E`/`D`), which always act on the sidebar without moving focus; global keys work either way
- **Mouse** A click on a panel moves the focus to it
- Hiding the sidebar with `b` pulls the focus back to the task list

## Navigation

Navigation keys act on the focused panel, except `J`/`K` which always navigate the sidebar:

- **`j/k`** or **`↓/↑`** Navigate the focused panel (down/up); in the sidebar the cursor also stops on the Labels and Projects group headers
- **`J/K`** Navigate the sidebar without moving focus; the cursor also stops on the Labels and Projects group headers
- **`PageUp`/`PageDown`** (fn+↑/↓ on macOS) Scroll the focused panel by one page, keeping the cursor on its screen row; on the first/last page the cursor jumps to the first/last entry
- **`Home`/`End`** Jump to the first/last entry of the focused panel
- **`→`** In the task list, expand the subtasks of the selected task, one level per press; tasks with subtasks are marked by a `▸`/`▾` chevron on their left (collapsed by default). In the sidebar, expand the folder or group under the cursor
- **`←`** In the task list, collapse the subtasks of the selected task. In the sidebar, collapse the folder or group under the cursor
- **`H`** Collapse the folder or group under the sidebar cursor (always sidebar, without moving focus)
- **`L`** Expand the folder or group under the sidebar cursor (always sidebar, without moving focus)
- **Mouse** Click on sidebar items or tasks to select them, scroll wheel to scroll; clicking a Labels/Projects group header collapses or expands it; clicking a task's chevron collapses or expands its subtasks

## Task Management

Act with the task list focused:

- **`Space`** or **`Enter`** Toggle the selected task. A pending task is completed, a completed or deleted one is restored.
- **`a`** Create new task
- **`e`** Edit selected task
- **`d`** or **`Delete`** Delete selected task (with confirmation). A deleted task is restored instead.
- **`p`** Cycle task priority
- **`y`** Copy the selected task's content to the clipboard
- **`t`** Set task due date to today
- **`T`** Set task due date to tomorrow
- **`w`** Set task due date to next week (Monday)
- **`W`** Set task due date to next week end (Saturday)

## Project and Label Management

Act with the sidebar focused:

- **`a`** On the Projects (or Labels) group header: create a new project (or label); anywhere else, create a new project
- **`e`** Edit the project or label under the sidebar cursor
- **`d`** Delete the project or label under the sidebar cursor (with confirmation)

The uppercase **`A`**, **`E`** and **`D`** always perform these sidebar actions without moving focus.

## System

- **`b`** Toggle sidebar visibility
- **`/`** Open task search dialog (search across all tasks)
- **`r`** Force sync with Todoist
- **`G`** Open the log dialog
- **`?`** or **`h`** Toggle help panel
- **`q`** Quit the application
- **`Esc`** Close the dialog on screen. With no dialog open, quit the application.
- **`Ctrl+C`** Quit application
- **`R`** Reload from the local cache. Available with `--debug` only.

## Dialogs

- **`Enter`** Confirm. In the search dialog, close it.
- **`Esc`** Cancel and close
- **`Tab`** Cycle the project of a task in the task create and edit dialogs, or the parent project in the project creation dialog
- **Type** In the search dialog, filter all tasks by content as you type
- **`Left/Right`** Move the cursor in the input field
- **`Backspace/Delete`** Edit the input field
- **`y`** In the info and error dialogs, copy their message to the clipboard; `j/k` scrolls a long message and any other key closes them

## Help Panel Scrolling

- **`↑/↓`** Scroll help content up/down
- **`Home/End`** Jump to top/bottom of help

## Interface Layout

### Layout Structure
- **Main Area**: Sidebar (views, projects, labels) | Tasks list (main area) - side by side

### Components
- **Sidebar (Left)**: The Inbox project and the Today, Tomorrow and Upcoming views on top, then all labels grouped under a collapsible **Labels** header and all projects under a collapsible **Projects** header; both groups start folded, and the group holding the active view reveals itself
  - Configurable width via `sidebar_width` in config
  - Hidden and shown with `b`, and `sidebar_visible` sets the state at startup
  - Long project names are automatically truncated with ellipsis (…)
  - Subtasks indented under their parent with plain spaces
- **Tasks List (Right)**: Shows tasks for the currently selected sidebar entry
  - Takes remaining width after the sidebar
  - Displays task content, priority, labels, and status
- **Focus Highlight**: The focused panel draws its border and title in the accent colour; `Tab` switches it
- **Help Panel**: Modal overlay accessible with `?` or `h`
- **Sync Toast**: Sync progress is shown in a corner toast, it does not block the interface

### Task Display Features
Tasks are displayed with:
- **Status Squares**: the square left of a task shows both its state and its priority - ■ red (P1, urgent), ■ orange (P2, high), ■ blue (P3, medium) or an uncolored ☐ outline (P4, normal) for active tasks; ☒ (completed), ✗ (deleted)
- **Label Badges**: Colored badges showing task labels
- **Task Content**: Truncated to fit the display width
- **Completion Visual**: Completed tasks appear dimmed
- **Interactive**: Press Space or Enter to toggle completion
