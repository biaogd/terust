use crate::Vault;
use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use terust_model::TerminalSettings;

impl Vault {
    pub fn desktop_preferences(&self) -> Result<Option<String>> {
        Ok(self
            .db()?
            .query_row(
                "SELECT preferences FROM desktop_preferences WHERE id=1",
                [],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn save_desktop_preferences(&self, json: &str) -> Result<()> {
        self.db()?.execute(
            "INSERT INTO desktop_preferences(id,preferences) VALUES (1,?) ON CONFLICT(id) DO UPDATE SET preferences=excluded.preferences",
            [json],
        )?;
        Ok(())
    }

    pub fn terminal_settings(&self) -> Result<TerminalSettings> {
        let db = self.db()?;
        let row = db
            .query_row(
                "SELECT theme, font_family, font_size, brighten_bold_text, option_is_meta, right_click_to_paste
                 FROM terminal_settings WHERE id = 1",
                [],
                |r| {
                    Ok(TerminalSettings {
                        theme: r.get(0)?,
                        font_family: r.get(1)?,
                        font_size: r.get::<_, i64>(2)?.clamp(
                            i64::from(TerminalSettings::MIN_FONT_SIZE),
                            i64::from(TerminalSettings::MAX_FONT_SIZE),
                        ) as u16,
                        brighten_bold_text: r.get::<_, i64>(3)? != 0,
                        option_is_meta: r.get::<_, i64>(4)? != 0,
                        right_click_to_paste: r.get::<_, i64>(5)? != 0,
                    })
                },
            )
            .optional()?;
        Ok(row.unwrap_or_default().normalized())
    }

    pub fn save_terminal_settings(&self, settings: &TerminalSettings) -> Result<()> {
        let settings = settings.clone().normalized();
        self.db()?.execute(
            "INSERT INTO terminal_settings(
                 id, theme, font_family, font_size, brighten_bold_text, option_is_meta, right_click_to_paste
             ) VALUES (1, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET
                 theme = excluded.theme,
                 font_family = excluded.font_family,
                 font_size = excluded.font_size,
                 brighten_bold_text = excluded.brighten_bold_text,
                 option_is_meta = excluded.option_is_meta,
                 right_click_to_paste = excluded.right_click_to_paste",
            params![
                settings.theme,
                settings.font_family,
                i64::from(settings.font_size),
                i64::from(settings.brighten_bold_text),
                i64::from(settings.option_is_meta),
                i64::from(settings.right_click_to_paste),
            ],
        )?;
        Ok(())
    }
}
