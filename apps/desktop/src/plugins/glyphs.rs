//! Vector assets for plugin windows and the offline preview.
use gpui::{AssetSource, SharedString};
use std::borrow::Cow;

pub struct Glyphs;

impl AssetSource for Glyphs {
    fn load(&self, key: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        if let Some(data) = key.strip_prefix("path:") {
            anyhow::ensure!(
                terust_plugin_sdk::ui::valid_icon_path(data),
                "Invalid vector icon"
            );
            return Ok(Some(Cow::Owned(format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 36 36' width='36' height='36'><path fill='white' d='{data}'/></svg>").into_bytes())));
        }
        let path = match key {
            "vault" => {
                "M5 3h14q2 0 2 2v13q0 2-2 2H5q-2 0-2-2V5q0-2 2-2M6 20v2m12-2v2M13 11a3.5 3.5 0 1 1-7 0 3.5 3.5 0 1 1 7 0M17 9v4"
            }
            "folder" => "M2 6q0-2 2-2h6l2 3h8q2 0 2 2v9q0 2-2 2H4q-2 0-2-2zM2 10h20",
            "bolt" => "m14 2-11 12h8l-1 8 11-13h-8z",
            "shell" => "M3 4h18v16H3zM7 9l3 3-3 3m6 0h4",
            "cli" => "m5 6 6 6-6 6m8 0h7",
            "plus" => "M12 4v16M4 12h16",
            "x" => "m6 6 12 12M6 18 18 6",
            "settings" => {
                "M10 2h4l.5 2.3 2.1 1.2 2.4-.6 2 3.5-1.8 1.7v3.8l1.8 1.7-2 3.5-2.4-.6-2.1 1.2L14 22h-4l-.5-2.3-2.1-1.2-2.4.6-2-3.5 1.8-1.7v-3.8L3 8.4l2-3.5 2.4.6 2.1-1.2zM15.5 12a3.5 3.5 0 1 1-7 0 3.5 3.5 0 0 1 7 0"
            }
            "sidebar" => "M4 4h16q2 0 2 2v12q0 2-2 2H4q-2 0-2-2V6q0-2 2-2M14 4v16m4-12h.1M18 12h.1",
            "down" => "M6 9l6 6 6-6",
            "next" => "M9 5l7 7-7 7",
            "up" => "M5 12l7-7 7 7m-7-7v15",
            "server" => "M3 4h18v6H3zM3 14h18v6H3zM7 7h.4M7 17h.4M16 7h2m-2 10h2",
            "cube" => "M12 2 3 7v10l9 5 9-5V7zM3 7l9 5 9-5m-9 5v10M7.5 4.5l9 5",
            "layers" => "m12 3 10 5-10 5L2 8zM2 12l10 5 10-5M2 16l10 5 10-5",
            "disk" => {
                "M20 6a8 3.5 0 1 1-16 0 8 3.5 0 1 1 16 0M4 6v12c0 4.5 16 4.5 16 0V6M4 12c0 4.5 16 4.5 16 0"
            }
            "net" => "M9 3h6v5H9zM2 16h6v5H2zM16 16h6v5h-6zM12 8v4M5 16v-4h14v4",
            "refresh" => "M20 10a8.1 8.1 0 1 0-1.2 6M20 4v6h-6",
            "search" => "M18 10.5a7.5 7.5 0 1 1-15 0 7.5 7.5 0 1 1 15 0M16 16l5 5",
            "more" => "M5 12h.1M12 12h.1M19 12h.1",
            "copy" => "M8 8h12v13H8zM4 16V3h12",
            "stop" => "M5 5h14v14H5z",
            "play" => "M6 4v16l13-8z",
            "out" => "M14 4h6v6M20 4 10 14M9 5H4v15h15v-5",
            "puzzle" => {
                "M4 4h6a3 3 0 1 1 5 0h5v6a3 3 0 1 0 0 5v5h-5a3 3 0 1 0-5 0H4v-5a3 3 0 1 1 0-5z"
            }
            "pin" => "M14 3l7 7-3 1-4 4-1 5-9-9 5-1 4-4zM8 16l-5 5",
            "check" => "M4 12l5 5L20 6",
            "file" => "M5 3h9l5 5v13H5zM14 3v6h5M8 13h8m-8 4h7",
            "chip" => {
                "M5 5h14v14H5zM9 9h6v6H9zM9 2v3m6-3v3M9 19v3m6-3v3M2 9h3m-3 6h3M19 9h3m-3 6h3"
            }
            "code" => "M8 6l-6 6 6 6M16 6l6 6-6 6M14 4l-4 16",
            "braces" => {
                "M9 3Q6 3 6 6v3q0 3-3 3 3 0 3 3v3q0 3 3 3M15 3q3 0 3 3v3q0 3 3 3-3 0-3 3v3q0 3-3 3"
            }
            "rocket" => {
                "M8 10Q12 3 21 3q0 8-7 13l-6-6zM8 10H3l4-4h5M14 16v5l4-4v-5M4 16l4 4-6 2zM16 9h.2"
            }
            "paint" => {
                "M12 2a10 10 0 1 0 0 20c4 0-1-6 4-6 7 0 8-12-4-14ZM7 9h.4M12 6h.4M17 9h.4M6 14h.4"
            }
            "activity" => "M2 13h5l3-9 4 16 3-7h5",
            "key" => "M13 12a5.5 5.5 0 1 1 1 1L6 21H3v-4l3-3h3z",
            "swap" => "M3 7h17l-4-4M21 17H4l4 4",
            "history" => "M4 11a8.25 8.25 0 1 1 1 6M4 5v6h6M12 7v6l4 2",
            "grid" => "M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z",
            "arrow" => "M5 12h14m-6-6 6 6-6 6",
            "clock" => "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M12 7v6l4 2",

            "nginx" => "m12 0 10.4 6v12L12 24 1.6 18V6zM7 17h2V10L15 18H17V7H15V14L9 6H7Z",
            _ => return Ok(None),
        };
        let (view, style) = match key {
            "nginx" => ("0 0 24 24", "fill='white' fill-rule='evenodd'"),
            "more" => ("0 0 24 24", "fill='none' stroke='white' stroke-width='3.6'"),
            _ => ("0 0 24 24", "fill='none' stroke='white' stroke-width='1.7'"),
        };
        Ok(Some(Cow::Owned(format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='{view}' width='32' height='32'><path {style} stroke-linejoin='round' stroke-linecap='round' d='{path}'/></svg>").into_bytes())))
    }

    fn list(&self, _: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}
