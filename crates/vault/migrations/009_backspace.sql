ALTER TABLE hosts ADD COLUMN backspace_ctrl_h INTEGER NOT NULL DEFAULT 0
    CHECK (backspace_ctrl_h IN (0, 1));
