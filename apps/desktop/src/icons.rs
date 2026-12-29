use gpui::{AssetSource, SharedString, Styled, Svg, px, rgb, svg};
use std::borrow::Cow;

// UI glyphs use GPUI tinting. The three agent assets use img to keep their
// original fills and the Codex gradient. See THIRD_PARTY.md for attribution.
const PATHS: &[(&str, &str)] = &[
    (
        "agents/codex.svg",
        r##"<path d="M19.503 0H4.496A4.496 4.496 0 000 4.496v15.007A4.496 4.496 0 004.496 24h15.007A4.496 4.496 0 0024 19.503V4.496A4.496 4.496 0 0019.503 0z" fill="#fff"/><path d="M9.064 3.344a4.578 4.578 0 012.285-.312c1 .115 1.891.54 2.673 1.275.01.01.024.017.037.021a.09.09 0 00.043 0 4.55 4.55 0 013.046.275l.047.022.116.057a4.581 4.581 0 012.188 2.399c.209.51.313 1.041.315 1.595a4.24 4.24 0 01-.134 1.223.123.123 0 00.03.115c.594.607.988 1.33 1.183 2.17.289 1.425-.007 2.71-.887 3.854l-.136.166a4.548 4.548 0 01-2.201 1.388.123.123 0 00-.081.076c-.191.551-.383 1.023-.74 1.494-.9 1.187-2.222 1.846-3.711 1.838-1.187-.006-2.239-.44-3.157-1.302a.107.107 0 00-.105-.024c-.388.125-.78.143-1.204.138a4.441 4.441 0 01-1.945-.466 4.544 4.544 0 01-1.61-1.335c-.152-.202-.303-.392-.414-.617a5.81 5.81 0 01-.37-.961 4.582 4.582 0 01-.014-2.298.124.124 0 00.006-.056.085.085 0 00-.027-.048 4.467 4.467 0 01-1.034-1.651 3.896 3.896 0 01-.251-1.192 5.189 5.189 0 01.141-1.6c.337-1.112.982-1.985 1.933-2.618.212-.141.413-.251.601-.33.215-.089.43-.164.646-.227a.098.098 0 00.065-.066 4.51 4.51 0 01.829-1.615 4.535 4.535 0 011.837-1.388zm3.482 10.565a.637.637 0 000 1.272h3.636a.637.637 0 100-1.272h-3.636zM8.462 9.23a.637.637 0 00-1.106.631l1.272 2.224-1.266 2.136a.636.636 0 101.095.649l1.454-2.455a.636.636 0 00.005-.64L8.462 9.23z" fill="url(#lobe-icons-codex-_R_0_)"/><defs><linearGradient gradientUnits="userSpaceOnUse" id="lobe-icons-codex-_R_0_" x1="12" x2="12" y1="3" y2="21"><stop stop-color="#B1A7FF"></stop><stop offset=".5" stop-color="#7A9DFF"></stop><stop offset="1" stop-color="#3941FF"></stop></linearGradient></defs>"##,
    ),
    (
        "agents/claude.svg",
        r##"<rect width="24" height="24" rx="5" fill="#D97954"/><g fill="white" fill-rule="evenodd" transform="translate(3.6 3.6) scale(.7)"><path d="M4.709 15.955l4.72-2.647.08-.23-.08-.128H9.2l-.79-.048-2.698-.073-2.339-.097-2.266-.122-.571-.121L0 11.784l.055-.352.48-.321.686.06 1.52.103 2.278.158 1.652.097 2.449.255h.389l.055-.157-.134-.098-.103-.097-2.358-1.596-2.552-1.688-1.336-.972-.724-.491-.364-.462-.158-1.008.656-.722.881.06.225.061.893.686 1.908 1.476 2.491 1.833.365.304.145-.103.019-.073-.164-.274-1.355-2.446-1.446-2.49-.644-1.032-.17-.619a2.97 2.97 0 01-.104-.729L6.283.134 6.696 0l.996.134.42.364.62 1.414 1.002 2.229 1.555 3.03.456.898.243.832.091.255h.158V9.01l.128-1.706.237-2.095.23-2.695.08-.76.376-.91.747-.492.584.28.48.685-.067.444-.286 1.851-.559 2.903-.364 1.942h.212l.243-.242.985-1.306 1.652-2.064.73-.82.85-.904.547-.431h1.033l.76 1.129-.34 1.166-1.064 1.347-.881 1.142-1.264 1.7-.79 1.36.073.11.188-.02 2.856-.606 1.543-.28 1.841-.315.833.388.091.395-.328.807-1.969.486-2.309.462-3.439.813-.042.03.049.061 1.549.146.662.036h1.622l3.02.225.79.522.474.638-.079.485-1.215.62-1.64-.389-3.829-.91-1.312-.329h-.182v.11l1.093 1.068 2.006 1.81 2.509 2.33.127.578-.322.455-.34-.049-2.205-1.657-.851-.747-1.926-1.62h-.128v.17l.444.649 2.345 3.521.122 1.08-.17.353-.608.213-.668-.122-1.374-1.925-1.415-2.167-1.143-1.943-.14.08-.674 7.254-.316.37-.729.28-.607-.461-.322-.747.322-1.476.389-1.924.315-1.53.286-1.9.17-.632-.012-.042-.14.018-1.434 1.967-2.18 2.945-1.726 1.845-.414.164-.717-.37.067-.662.401-.589 2.388-3.036 1.44-1.882.93-1.086-.006-.158h-.055L4.132 18.56l-1.13.146-.487-.456.061-.746.231-.243 1.908-1.312-.006.006z"/></g>"##,
    ),
    (
        "agents/cursor.svg",
        r##"<rect width="24" height="24" rx="5" fill="#111214"/><g fill-rule="evenodd" transform="translate(3.6 3.6) scale(.7)"><path d="M22.106 5.68L12.5.135a.998.998 0 00-.998 0L1.893 5.68a.84.84 0 00-.419.726v11.186c0 .3.16.577.42.727l9.607 5.547a.999.999 0 00.998 0l9.608-5.547a.84.84 0 00.42-.727V6.407a.84.84 0 00-.42-.726zm-.603 1.176L12.228 22.92c-.063.108-.228.064-.228-.061V12.34a.59.59 0 00-.295-.51l-9.11-5.26c-.107-.062-.063-.228.062-.228h18.55c.264 0 .428.286.296.514z"/></g>"##,
    ),
    (
        "transfer-pause",
        r#"<rect x="5" y="4" width="5" height="16" rx="1.5"/><rect x="14" y="4" width="5" height="16" rx="1.5"/>"#,
    ),
    (
        "transfer-resume",
        r#"<path d="M6 4a1 1 0 0 1 1.5-.9l13 8a1 1 0 0 1 0 1.8l-13 8A1 1 0 0 1 6 20Z"/>"#,
    ),
    (
        "transfer-retry",
        r#"<path d="M4 4v6h6M4 10a8 8 0 1 1 1 7" stroke="white" stroke-width="2" fill="none" stroke-linejoin="round" stroke-linecap="round"/>"#,
    ),
    (
        "transfer-done",
        r#"<path d="m4 12 5 5L20 6" stroke="white" stroke-width="2.5" fill="none" stroke-linejoin="round" stroke-linecap="round"/>"#,
    ),
    (
        "log-time",
        r#"<path fill-rule="evenodd" d="M12 1a11 11 0 1 0 0 22 11 11 0 1 0 0-22zm-1 3h2v9H5v-2h6z"/>"#,
    ),
    (
        "log-ascending",
        r#"<path d="M2 5h5M2 12h8M2 19h11M18 21V3m-4 4 4-4 4 4" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
    ),
    (
        "log-descending",
        r#"<path d="M2 5h11M2 12h8M2 19h5M18 3v18m-4-4 4 4 4-4" fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
    ),
    (
        "bookmark",
        r#"<path d="M5 21V5a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v16l-7-7z" fill="none" stroke="white" stroke-width="2" stroke-linejoin="round"/>"#,
    ),
    (
        "bookmark-filled",
        r#"<path d="M4 22V5a3 3 0 0 1 3-3h10a3 3 0 0 1 3 3v17l-8-7z"/>"#,
    ),
    (
        "fingerprint",
        r#"<g fill="none" stroke="white" stroke-width="2.5" stroke-linecap="round"><path d="M2 12a10 10 0 0 1 15-8.66M20 6a10 10 0 0 1 2 6v3M7 20V12a5 5 0 0 1 10 0v1m0 5v2m-5-8v10"/></g>"#,
    ),
    (
        "move-vault",
        r#"<g stroke="white" stroke-width="2" fill="none" stroke-linejoin="round"><rect x="2" y="2" width="15" height="15" rx="2"/><path d="M6 6l7 7m-6 0h6V7"/><path d="M20 7h2v15H7v-2" stroke-dasharray="2 2"/></g>"#,
    ),
    (
        "cloud",
        r#"<path d="M7 19a5 5 0 0 1-1.1-9.88A6.6 6.6 0 0 1 18.65 8 5.6 5.6 0 0 1 18 19H7Z" fill="none" stroke="white" stroke-width="1.8"/>"#,
    ),
    (
        "sync-arrows",
        r#"<path d="M20 11a8 8 0 0 0-14-4L4 10m0-5v5h5m-5 3a8 8 0 0 0 14 4l2-3m0 5v-5h-5" fill="none" stroke="white" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.8"/>"#,
    ),
    (
        "cloud-error",
        r#"<g fill="none" stroke="white" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.8"><path d="M7 19a5 5 0 0 1-1.1-9.88A6.6 6.6 0 0 1 18.65 8 5.6 5.6 0 0 1 18 19H7Z"/><path d="M12 8v4.5"/></g><circle cx="12" cy="15.5" r="1.1"/>"#,
    ),
    (
        "cloud-sync",
        r#"<g fill="none" stroke="white" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.8"><path d="M7 19a5 5 0 0 1-1.1-9.88A6.6 6.6 0 0 1 18.65 8 5.6 5.6 0 0 1 18 19H7Z"/><path d="m9 12 2.1 2.1L15.5 10"/></g>"#,
    ),
    (
        "forward-terminal",
        r#"<g fill="none" stroke="white" stroke-linecap="round" stroke-linejoin="round"><path stroke-width="1.5" d="M6 19a5.4 5.4 0 0 1-1.5-10.5A5.3 5.3 0 0 1 12 4a5.2 5.2 0 0 1 7.5 5.2A5.4 5.4 0 0 1 18 19a7 7 0 0 1-12 0Z"/><path d="m9 10 2.5 1.5L9 13m4 1h2"/></g>"#,
    ),
    (
        "forward-flame",
        r#"<path d="M11 1c1 6-8 9-8 15a9 8 0 0 0 18 0C21 10 16 5 11 1Z"/>"#,
    ),
    (
        "forward-secure",
        r#"<path d="M2 2l20 20" stroke="white" stroke-linecap="round" stroke-width="1.15"/>"#,
    ),
    (
        "forward-direct",
        r#"<path d="M2 22 22 2" stroke="white" stroke-linecap="round" stroke-width="1.15"/>"#,
    ),
    (
        "forward-rails",
        r#"<path d="M.6 3.4l20 20M3.4.6l20 20" fill="none" stroke="white" stroke-linecap="round" stroke-width="1.1"/>"#,
    ),
    (
        "forward-dashes",
        r#"<path d="M.6 20.6l20-20m-17.2 22.8 20-20" fill="none" stroke="white" stroke-linecap="round" stroke-width="1.1" stroke-dasharray="4 3"/>"#,
    ),
    (
        "external-link",
        r#"<path d="M10 5H5v14h14v-5M13 4h7v7M20 4 10 14" fill="none" stroke="white" stroke-linecap="round" stroke-linejoin="round" stroke-width="2"/>"#,
    ),
    (
        "serial",
        r#"<path d="M2 6h3v5h2V6h3v5h4V6h3v5h2V6h3v8h-3v3h-4v2H9v-2H5v-3H2z"/>"#,
    ),
    (
        "backspace",
        r#"<path fill-rule="evenodd" d="M1 12 8 4h14v16H8zm9-3 3 3-3 3 1.5 1.5 3-3 3 3L19 15l-3-3 3-3-1.5-1.5-3 3-3-3z"/>"#,
    ),
    (
        "plus-circle",
        r#"<g fill="none" stroke="white" stroke-width="2.2"><circle cx="12" cy="12" r="10"/><path d="M6 12h12m-6-6v12"/></g>"#,
    ),
    (
        "chevron-down",
        r#"<path d="m4 8 8 8 8-8" fill="none" stroke="white" stroke-width="3"/>"#,
    ),
    (
        "chevron-up",
        r#"<path d="m4 16 8-8 8 8" fill="none" stroke="white" stroke-width="3"/>"#,
    ),
    (
        "chevron-left",
        r#"<path d="m15 5-7 7 7 7" fill="none" stroke="white" stroke-width="2.5"/>"#,
    ),
    (
        "chevron-right",
        r#"<path d="m9 5 7 7-7 7" fill="none" stroke="white" stroke-width="2.5"/>"#,
    ),
    (
        "user",
        r#"<circle cx="12" cy="7" r="4"/><path d="M3 22v-3c0-7 18-7 18 0v3z"/>"#,
    ),
    (
        "users",
        r#"<circle cx="9" cy="7.5" r="3.2"/><path d="M2.5 20.5v-2.2c0-4.8 13-4.8 13 0v2.2z"/><circle cx="16.8" cy="8.5" r="2.5"/><path d="M15.8 14.3c3.5.3 6.2 1.8 6.2 4.3v1.9h-5v-2.1c0-1.6-.4-3-1.2-4.1z"/>"#,
    ),
    (
        "password",
        r#"<path fill-rule="evenodd" d="M1 4h22v16H1zm3 6v3h3v-3zm6 0v3h3v-3zm6 0v3h3v-3z"/>"#,
    ),
    (
        "eye",
        r#"<path d="M1 12q11-16 22 0Q12 28 1 12z" fill="none" stroke="white" stroke-width="2"/><circle cx="12" cy="12" r="3"/>"#,
    ),
    (
        "eye-off",
        r#"<path d="M1 12q11-16 22 0Q12 28 1 12zM2 2l20 20" fill="none" stroke="white" stroke-width="2"/>"#,
    ),
    (
        "server",
        r#"<path fill-rule="evenodd" d="M4 3h16q1 0 1 2v4q0 2-2 2H5q-2 0-2-2V5q0-2 1-2zm2 3v2h2V6zm4 0v2h2V6zM4 13h16q1 0 1 2v4q0 2-2 2H5q-2 0-2-2v-4q0-2 1-2zm2 3v2h2v-2zm4 0v2h2v-2z"/>"#,
    ),
    (
        "groups",
        r#"<path d="M2 2h10v10H2zm13 0h7v7h-7zM8 15h14v7H8zM2 14h4v6H2z"/>"#,
    ),
    (
        "folder",
        r#"<path d="M2 4h8l2 3h8a2 2 0 0 1 2 2v10a1 1 0 0 1-1 1H3a1 1 0 0 1-1-1z"/>"#,
    ),
    (
        "tag",
        r#"<path fill-rule="evenodd" d="M2 3h10l10 10-9 9L2 11zm4 4a1.5 1.5 0 1 0 3 0 1.5 1.5 0 0 0-3 0z"/>"#,
    ),
    (
        "vault",
        r#"<g fill="none" stroke="white" stroke-width="2.2" stroke-linecap="round"><rect x="2.5" y="3.5" width="19" height="16" rx="3"/><circle cx="13.5" cy="11.5" r="3.5"/><path d="M6 9v5m1 5.5V22m10-2.5V22"/></g>"#,
    ),
    (
        "vault-solid",
        r#"<path fill-rule="evenodd" d="M5 4h14a3 3 0 0 1 3 3v9a3 3 0 0 1-3 3h-1v2h-2.5v-2h-7v2H6v-2H5a3 3 0 0 1-3-3V7a3 3 0 0 1 3-3zm2 5.2v4.6h2V9.2H7zm7.5-.7a3.3 3.3 0 1 0 0 6.6 3.3 3.3 0 0 0 0-6.6zm0 1.8a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3z"/>"#,
    ),
    (
        "file",
        r#"<path fill="none" stroke="white" stroke-width="1.8" stroke-linejoin="round" d="M6 2h8l5 5v15H6zm8 0v6h5M9 12h7m-7 4h7"/>"#,
    ),
    (
        "import",
        r#"<path fill="none" stroke="white" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" d="M12 2v13m-4-4 4 4 4-4M4 12v8h16v-8"/>"#,
    ),
    (
        "search",
        r#"<circle cx="10" cy="10" r="6.5" fill="none" stroke="white" stroke-width="2.4"/><path d="m14 16 2-2 6 6-2 2z"/>"#,
    ),
    (
        "pencil",
        r#"<path d="m3 17 12-12 4 4L7 21l-5 1zm14-14 2-2 4 4-2 2z"/>"#,
    ),
    (
        "key",
        r#"<path fill-rule="evenodd" d="M10 1a6 6 0 0 0-2 11.66V22h4v-3h2v-3h-2v-3.34A6 6 0 0 0 10 1zm0 3a2 2 0 1 1 0 4 2 2 0 0 1 0-4z"/>"#,
    ),
    (
        "forward",
        r#"<path d="m13 2 9 8-9 8v-5c-5 0-8 2-11 6 0-8 3-12 11-13z"/>"#,
    ),
    (
        "package",
        r#"<path d="M12 1 2 6l4 2 10-5zM18 4 8 9l4 2 10-5zM1 7v10l10 6V13zm12 6v10l10-6V7z"/>"#,
    ),
    (
        "braces",
        r#"<path fill="none" stroke="white" stroke-width="2.6" d="M9 3C3 3 8 10 3 12c5 2 0 9 6 9m6-18c6 0 1 7 6 9-5 2 0 9-6 9"/>"#,
    ),
    (
        "agent",
        r#"<path fill-rule="evenodd" d="m12 1 9 4v7c0 5-4 9-9 11-5-2-9-6-9-11V5zm-1 6v2H9v6h6V9h-2V7z"/>"#,
    ),
    (
        "proxy",
        r#"<path d="M2 5h3v3H2zm5 0h3v3H7zm5 0h4V2l6 5-6 5V8h-4zM22 16h-3v3h3zm-5 0h-3v3h3zm-5 0H8v-4l-6 6 6 5v-4h4z"/>"#,
    ),
    (
        "encoding",
        r#"<circle cx="12" cy="12" r="10" fill="none" stroke="white" stroke-width="2"/><path d="m8 9-3 3 3 3m8-6 3 3-3 3m-3-8-2 10" fill="none" stroke="white" stroke-width="2"/>"#,
    ),
    ("bolt", r#"<path d="M14 1 3 14h8l-2 9 12-14h-8z"/>"#),
    (
        "clock",
        r#"<circle cx="12" cy="12" r="9" fill="none" stroke="white" stroke-width="2.6"/><path d="M11 5h2v7l-5 4-1-2 4-3z"/>"#,
    ),
    (
        "grid",
        r#"<path d="M2 2h9v9H2zm11 0h9v9h-9zM2 13h9v9H2zm11 0h9v9h-9z"/>"#,
    ),
    (
        "list",
        r#"<path d="M2 3h4v4H2zm7 0h13v4H9zM2 10h4v4H2zm7 0h13v4H9zM2 17h4v4H2zm7 0h13v4H9z"/>"#,
    ),
    (
        "icons/check.svg",
        r#"<path fill="none" stroke="white" stroke-width="2" d="m3 12 6 6L21 6"/>"#,
    ),
    (
        "icons/chevron-right.svg",
        r#"<path fill="none" stroke="white" stroke-width="2" d="m9 5 7 7-7 7"/>"#,
    ),
    (
        "duplicate",
        r#"<g fill="none" stroke="white" stroke-width="2"><rect x="8" y="7" width="12" height="15" rx="2"/><path d="M15 4V2H3v15h2"/></g>"#,
    ),
    (
        "link",
        r#"<path fill="none" stroke="white" stroke-width="2" d="m9 15 6-6m-5 7-2 2a4 4 0 0 1-6-6l4-4a4 4 0 0 1 6 0m0 8a4 4 0 0 0 6 0l4-4a4 4 0 0 0-6-6l-2 2"/>"#,
    ),
    (
        "remove",
        r#"<path d="M3 5h18v2H3zm5-3h8v2H8zM5 9h14l-1 13H6z"/>"#,
    ),
    (
        "rocket",
        r#"<path fill-rule="evenodd" d="M21 2C16 2 11 5 8 9L4 9 1 12l6 1 4 4 1 6 3-3v-4c4-3 7-8 7-14zM14 8a2 2 0 1 1 4 0 2 2 0 0 1-4 0zM6 16l2 2-5 3z"/>"#,
    ),
    (
        "local-session",
        r#"<path d="M12 19H3a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h15a2 2 0 0 1 2 2v1M5 8l3 3-3 3m5 0h3" fill="none" stroke="white" stroke-width="1.8"/><circle cx="18" cy="11" r="3"/><path d="M12 21a6 6 0 0 1 12 0z"/>"#,
    ),
    (
        "tools-panel",
        r#"<g fill="none" stroke="white" stroke-width="1.8"><rect x="2" y="4" width="20" height="16" rx="2"/><path d="M15 4v16m3-12h1m-1 4h1m-1 4h1"/></g>"#,
    ),
    (
        "terminal",
        r#"<path fill-rule="evenodd" d="M3 3h18v18H3zm3 5 4 4-4 4 2 1 5-5-5-5zm8 7h4v2h-4z"/>"#,
    ),
    (
        "close-drawer",
        r#"<path fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" d="M4 12h11m-4-4 4 4-4 4M19 5v14"/>"#,
    ),
    (
        "more-horizontal",
        r#"<circle cx="5.5" cy="12" r="1.8"/><circle cx="12" cy="12" r="1.8"/><circle cx="18.5" cy="12" r="1.8"/>"#,
    ),
    (
        "drop-key-file",
        r#"<g fill="none" stroke="white" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect x="10.8" y="1.8" width="9.2" height="9.2" rx="1.8" stroke-dasharray="2.1 2"/><path d="M15.4 4.5v3.8m-1.9-1.9h3.8"/><path d="M13 21.5H6.2a1.8 1.8 0 0 1-1.8-1.8v-7.2a1.8 1.8 0 0 1 1.8-1.8h7.4a1.8 1.8 0 0 1 1.8 1.8v4.8"/></g>"#,
    ),
    (
        "drop-key-arrow",
        r#"<path fill="none" stroke="white" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" d="M18.2 22.4 12.6 16.8m0 4.3v-4.3h4.3"/>"#,
    ),
    (
        "alert-circle",
        r#"<circle cx="12" cy="12" r="9.5" fill="none" stroke="white" stroke-width="2"/><path d="M12 7.5v5.3" fill="none" stroke="white" stroke-width="2" stroke-linecap="round"/><circle cx="12" cy="16.4" r="1.25"/>"#,
    ),
    (
        "copy",
        r#"<g fill="none" stroke="white" stroke-width="2" stroke-linejoin="round"><rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></g>"#,
    ),
    (
        "plus",
        r#"<path fill="none" stroke="white" stroke-width="2.2" stroke-linecap="round" d="M12 5v14M5 12h14"/>"#,
    ),
    (
        "close",
        r#"<path fill="none" stroke="white" stroke-width="2.2" stroke-linecap="round" d="M6 6l12 12M18 6 6 18"/>"#,
    ),
    (
        "certificate",
        r#"<path fill-rule="evenodd" d="M5 2h10l4 4v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2zm9 1.5V7h3.5zM12 10a3 3 0 1 0 0 6 3 3 0 0 0 0-6zm-1.5 6.8L9 21l3-1.4L15 21l-1.5-4.2z"/>"#,
    ),
    (
        "fido2",
        r#"<path fill-rule="evenodd" d="M2 8a2 2 0 0 1 2-2h11a2 2 0 0 1 2 2v1h4a1 1 0 0 1 1 1v4a1 1 0 0 1-1 1h-4v1a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2zm7.5 1.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5z"/>"#,
    ),
    (
        "ssh-id",
        r#"<g fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 8V6a2 2 0 0 1 2-2h2m8 0h2a2 2 0 0 1 2 2v2m0 8v2a2 2 0 0 1-2 2h-2M8 20H6a2 2 0 0 1-2-2v-2"/><circle cx="9.5" cy="10" r="0.8" fill="white"/><circle cx="14.5" cy="10" r="0.8" fill="white"/><path d="M9.5 14.5c.8.8 1.6 1.2 2.5 1.2s1.7-.4 2.5-1.2"/></g>"#,
    ),
    (
        "local-host",
        r#"<g fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3.5 10.5 12 3.5l8.5 7V19a1.5 1.5 0 0 1-1.5 1.5H5A1.5 1.5 0 0 1 3.5 19z"/><path d="m8.2 12.2 2.4 2-2.4 2M12.6 16.4h3.2"/></g>"#,
    ),
    (
        "arrow-left",
        r#"<path fill="none" stroke="white" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" d="M19 12H5m6-6-6 6 6 6"/>"#,
    ),
    (
        "sort-card",
        r#"<g fill="none" stroke="white" stroke-width="2" stroke-linecap="round"><rect x="3" y="3" width="18" height="18" rx="2.5"/><path d="M3 7h18M7 11h.1m3 0h.1m3 0h.1m3 0h.1M7 14h.1m3 0h.1m3 0h.1m3 0h.1M7 17h.1m3 0h.1"/></g>"#,
    ),
    (
        "file-page-bg",
        r#"<path d="M3.5 2h11.5l5.5 5.5v14.5h-17z"/>"#,
    ),
    (
        "file-page-border",
        r#"<path fill="none" stroke="white" stroke-width="1.5" stroke-linejoin="round" d="M3.5 2h11.5l5.5 5.5v14.5h-17zm11.5 0v5.5h5.5"/>"#,
    ),
    (
        "arrow-up",
        r#"<path fill="none" stroke="white" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" d="M12 19V5m-6 6 6-6 6 6"/>"#,
    ),
    (
        "arrow-down",
        r#"<path fill="none" stroke="white" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" d="M12 5v14m-6-6 6 6 6-6"/>"#,
    ),
    (
        "plug",
        r#"<path fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" d="M12 22v-5m-3-9V2m6 6V2M6 8h12v4a6 6 0 0 1-12 0z"/>"#,
    ),
    (
        "shield",
        r#"<path fill="none" stroke="white" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" d="M12 2 4 5v6c0 5 3.4 9.3 8 11 4.6-1.7 8-6 8-11V5z"/>"#,
    ),
    (
        "palette",
        r#"<g fill="none" stroke="white" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2a10 10 0 1 0 0 20h1.5a2.5 2.5 0 0 0 0-5H12a2 2 0 0 1 0-4h6a4 4 0 0 0 4-4 7 7 0 0 0-10-7z"/><circle cx="7.5" cy="10.5" r="1" fill="white"/><circle cx="11.5" cy="7.5" r="1" fill="white"/><circle cx="16.5" cy="9.5" r="1" fill="white"/></g>"#,
    ),
];

pub struct Icons;

impl AssetSource for Icons {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        #[cfg(feature = "plugins")]
        if let Some(name) = path.strip_prefix("plugin/") {
            return crate::plugins::glyphs::Glyphs.load(name);
        }
        let path = if path == "icons/eye.svg" { "eye" } else { path };
        // GPUI caches full-color images at their intrinsic size. Rasterize at
        // the largest badge size so the overview never upscales a smaller icon.
        let size = if path.starts_with("agents/") { 36 } else { 24 };
        Ok(PATHS.iter().find(|(name, _)| *name == path).map(|(_, shape)| {
            Cow::Owned(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="{size}" height="{size}" fill="white">{shape}</svg>"#).into_bytes())
        }))
    }
    fn list(&self, _: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(PATHS.iter().map(|(name, _)| (*name).into()).collect())
    }
}

pub fn icon(name: &'static str, size: f32, color: u32) -> Svg {
    svg().path(name).size(px(size)).text_color(rgb(color))
}
