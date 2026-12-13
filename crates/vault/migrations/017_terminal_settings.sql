CREATE TABLE IF NOT EXISTS terminal_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    theme TEXT NOT NULL DEFAULT 'Termius Dark',
    font_family TEXT NOT NULL DEFAULT 'Source Code Pro',
    font_size INTEGER NOT NULL DEFAULT 14,
    brighten_bold_text INTEGER NOT NULL DEFAULT 0,
    option_is_meta INTEGER NOT NULL DEFAULT 0,
    right_click_to_paste INTEGER NOT NULL DEFAULT 0
);
