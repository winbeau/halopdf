//! Tool groups and their keys (8.3, "Keyboard path for tools"): a plain letter picks the group's last-used tool and
//! Shift with the letter, or a repeated chord, cycles to the next enabled tool.
//!
//! A group is a rail slot ([`ToolSlot`]), a tool is a command ([`RailTool`]), and the tool each slot showed last is
//! [`LastUsed`]: [`tool_pick`] reads those and keeps no store of its own.
//!
//! The app declares the commands in its `#[derive(CommandSet)]` enum, because a command set is static and the
//! groups are the app's data. Per group it declares:
//!
//! - one command per tool, `kind = "tool"` with the group name: the tool's menu row and rail button run it, and it
//!   carries no letter of its own when the group has a pick command;
//! - a pick command, `kind = "command"`, bound to the letter: its handler calls [`tool_pick`] with
//!   [`PickStep::Last`];
//! - a cycle command, `kind = "command"`, bound to Shift with the letter: its handler calls [`tool_pick`] with
//!   [`PickStep::Next`].
//!
//! Tools of one group that share a chord reach the app as one fired command with `Fired::cycle` set;
//! [`PickStep::of`] reads it.


