//! The custom-drawn controls of the editor: the stage and the timeline.

pub mod draw;
pub mod stage_canvas;
pub mod timeline_layout;
pub mod timeline_view;

/// What a control tells the window: the document changed (`command` empty) or a key command was pressed.
#[derive(kubuno_desktop::views::events::EventArgs, Debug, Clone, Default, PartialEq)]
pub struct ChangedEventArgs {
    /// Empty for a document / view change; else a command name (`play_pause`, `first`, `last`, `prev`,
    /// `next`, `tool:<id>`, `zoom`).
    pub command: String,
}

/// The command a plain key stands for in the stage and the timeline (`None` when the key is not one).
pub fn key_command(vk_code: u16, ctrl_or_alt: bool) -> Option<&'static str> {
    use kubuno_desktop::controls::host::vk;
    if ctrl_or_alt {
        return None;
    }
    Some(match vk_code {
        k if k == vk::SPACE => "play_pause",
        k if k == vk::HOME => "first",
        k if k == vk::END => "last",
        // `,` and `.` (OEM keys), like the web editor, and the arrows.
        k if k == vk::LEFT || k == 0xBC => "prev",
        k if k == vk::RIGHT || k == 0xBE => "next",
        k if k == vk::letter('V') => "tool:select",
        k if k == vk::letter('R') => "tool:rectangle",
        k if k == vk::letter('E') => "tool:ellipse",
        k if k == vk::letter('T') => "tool:text",
        k if k == vk::letter('H') => "tool:hand",
        k if k == vk::letter('K') => "keyframe",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_keys_map_to_commands() {
        use kubuno_desktop::controls::host::vk;
        assert_eq!(key_command(vk::SPACE, false), Some("play_pause"));
        assert_eq!(key_command(0xBC, false), Some("prev"));
        assert_eq!(key_command(vk::letter('R'), false), Some("tool:rectangle"));
        assert_eq!(key_command(vk::SPACE, true), None);
        assert_eq!(key_command(vk::letter('Q'), false), None);
    }
}
