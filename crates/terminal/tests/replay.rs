use terust_terminal::{Modifiers, Screen};

#[test]
fn wheel_routes_to_mouse_then_alternate_cursor_keys_then_history() {
    let mut screen = Screen::new(300, 24);
    let wheel = |s: &Screen, lines| s.wheel_input(lines, 4, 2, Modifiers::default());
    assert_eq!(wheel(&screen, 2), None);
    screen.feed(b"\x1b[?1049h");
    assert_eq!(wheel(&screen, -2).unwrap(), b"\x1b[B\x1b[B");
    screen.feed(b"\x1b[?1h\x1b[?1002h\x1b[?1006h");
    assert_eq!(wheel(&screen, 2).unwrap(), b"\x1b[<64;5;3M");
    assert_eq!(wheel(&screen, -1).unwrap(), b"\x1b[<65;5;3M");
    assert_eq!(wheel(&screen, 0), None);
    screen.feed(b"\x1b[?1002l");
    assert_eq!(wheel(&screen, 1).unwrap(), b"\x1bOA");
    assert_eq!(wheel(&screen, i32::MIN).unwrap().len(), 64 * 3);
    screen.feed(b"\x1b[?1007l");
    assert_eq!(wheel(&screen, 1), None);
    screen.feed(b"\x1b[?1007h\x1b[?1049l");
    assert_eq!(wheel(&screen, 1), None);
}

#[test]
fn wheel_coordinates_respect_encoding_and_reconnect_resets_reporting() {
    let mut screen = Screen::new(300, 24);
    let wheel = |s: &Screen, x| s.wheel_input(-1, x, 30, Modifiers::default());
    screen.feed(b"\x1b[?1000h");
    assert_eq!(wheel(&screen, 222).unwrap(), b"\x1b[Ma\xff8");
    assert_eq!(wheel(&screen, 223), None);
    screen.feed(b"\x1b[?1005h");
    assert_eq!(wheel(&screen, 223).unwrap(), b"\x1b[Ma\xc4\x808");
    screen.feed(b"\x1b[?1003h\x1b[?1006h\x1b[?1007l");
    assert_eq!(wheel(&screen, 320).unwrap(), b"\x1b[<65;300;24M");
    screen.resume_session();
    assert_eq!(wheel(&screen, 1), None);
    screen.feed(b"\x1b[?1049h");
    assert_eq!(wheel(&screen, 1).unwrap(), b"\x1b[B");
    screen.feed(b"\x1b[?1002h");
    assert_eq!(wheel(&screen, 1).unwrap(), b"\x1b[Ma\"8");
}

#[test]
fn completion_uses_only_an_echoed_command_word_and_bells_are_consumed_once() {
    let mut screen = Screen::new(64, 8);
    screen.feed(b"Password: se");
    assert!(screen.command_prefix().is_none());
    screen.feed(b"\r\nexample % car\x07");
    assert_eq!(screen.command_prefix().as_deref(), Some("car"));
    assert!(screen.take_bell());
    assert!(!screen.take_bell());
    screen.feed(b"go bu");
    assert!(screen.command_prefix().is_none());
    screen.feed(b"\x1b[?1049h$ car");
    assert!(screen.command_prefix().is_none());
}

#[test]
fn search_tracks_literal_matches_in_scrollback_and_soft_wrapped_wide_text() {
    use terust_terminal::Find;
    let mut screen = Screen::new(9, 3);
    screen.feed("a.[x]\r\nno match\r\n1234567终端test\r\nA.[X]\r\nlast".as_bytes());
    screen.find("a.[x]", Find::Newest);
    assert_eq!(screen.selection().as_deref(), Some("A.[X]"));
    screen.find("a.[x]", Find::Previous);
    assert_eq!(screen.selection().as_deref(), Some("a.[x]"));
    assert!(
        screen
            .cells()
            .any(|cell| cell.selected && cell.glyph == 'a')
    );
    screen.find("a.[x]", Find::Next);
    assert_eq!(screen.selection().as_deref(), Some("A.[X]"));
    screen.find("a.[x]", Find::Next);
    assert_eq!(screen.selection().as_deref(), Some("a.[x]"));
    screen.find("终端test", Find::Newest);
    assert_eq!(screen.selection().as_deref(), Some("终端test"));
    screen.find("missing", Find::Newest);
    assert!(screen.selection().is_none());
    screen.find("last", Find::Newest);
    assert_eq!(screen.selection().as_deref(), Some("last"));
    screen.find("", Find::Newest);
    assert!(screen.selection().is_none());
}

#[test]
fn fragmented_utf8_sgr_and_cursor_reports_share_one_grid() {
    let mut screen = Screen::new(12, 3);
    let bytes = "\x1b[1m中\x1b[0m!".as_bytes();
    for byte in bytes {
        assert!(screen.feed(&[*byte]).is_empty());
    }
    let visible: Vec<_> = screen.cells().filter(|c| c.row == 0).collect();
    assert!(visible[0].style.bold);
    assert_eq!(visible[0].glyph, '中');
    assert!(visible[1].hidden);
    assert_eq!(visible[2].glyph, '!');
    assert!(!visible[2].style.bold);
    assert_eq!(screen.cursor(), (3, 0));
    assert_eq!(screen.feed(b"\x1b[6n"), b"\x1b[1;4R");
}
#[test]
fn full_screen_apps_switch_keyboard_and_paste_modes_and_restore_shell() {
    let mut screen = Screen::new(10, 3);
    screen.feed(b"shell\x1b[?1049h\x1b[?1h\x1b[?2004h");
    assert_eq!(screen.key("up", Modifiers::default()).unwrap(), b"\x1bOA");
    assert_eq!(screen.paste("a\nb"), b"\x1b[200~a\nb\x1b[201~");
    screen.feed(b"\x1b[?1049l\x1b[?1l\x1b[?2004l");
    assert_eq!(screen.key("up", Modifiers::default()).unwrap(), b"\x1b[A");
    assert_eq!(screen.paste("a\r\nb"), b"a\rb");
    screen.start_selection(0, 0, false, false);
    screen.extend_selection(4, 0, true);
    assert_eq!(screen.selection().as_deref(), Some("shell"));
    assert!(screen.resize(20, 6));
    assert!(!screen.resize(20, 6));
}

#[test]
fn reconnect_keeps_shell_output_and_starts_with_fresh_input_modes() {
    let mut screen = Screen::new(20, 3);
    screen.feed(b"before\r\n\x1b[?1049h\x1b[?1h\x1b[?2004h\x1b[");
    screen.resume_session();
    screen.feed(b"after");
    assert_eq!(screen.key("up", Modifiers::default()).unwrap(), b"\x1b[A");
    assert_eq!(screen.paste("a\nb"), b"a\rb");
    let row = |number| {
        screen
            .cells()
            .filter(|cell| cell.row == number)
            .map(|cell| cell.glyph)
            .collect::<String>()
    };
    assert_eq!(row(0).trim_end(), "before");
    assert_eq!(row(1).trim_end(), "after");
}
