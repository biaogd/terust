use super::*;

const INFO: &str = include_str!("../../../../plugins/session-info/plugin.toml");

#[test]
fn window_actions_are_opt_in_and_independent_of_shortcuts() -> Result<()> {
    let default = Manifest::parse(INFO)?;
    assert!(!default.titlebar_actions);
    let enabled = Manifest::parse(&format!("titlebar_actions=true\n{INFO}"))?;
    assert!(enabled.titlebar_actions);
    assert_eq!(enabled.toolbar, default.toolbar);
    assert!(Manifest::parse(&format!("titlebar_actions='yes'\n{INFO}")).is_err());
    Ok(())
}

#[test]
fn terminal_grant_is_distinct_and_requires_a_click() -> Result<()> {
    let src = r#"id="sample"
name="Sample"
version="1.0.0"
abi=7
permissions=["terminal.open"]
[commands]
click=["top"]
"#;
    assert!(Manifest::parse(&src.replace("abi=7", "abi=6")).is_err());
    let manifest = Manifest::parse(src)?;
    let mut options = TerminalOptions {
        title: "Tasks · top".into(),
        command: "top".into(),
    };
    let op = Op::OpenTerminal(options.clone());
    assert!(manifest.allows(&op));
    assert!(!Manifest::parse(INFO)?.allows(&op));
    assert!(!manifest.allows(&Op::Exec {
        command: "top".into(),
        stream: false
    }));
    manifest.review_terminal(&options, true)?;
    assert!(manifest.review_terminal(&options, false).is_err());
    options.title = "line\nbreak".into();
    assert!(manifest.review_terminal(&options, true).is_err());
    options.title = "Tasks".into();
    options.command = "other".into();
    assert!(manifest.review_terminal(&options, true).is_err());
    Ok(())
}

#[test]
fn manifest_is_closed_and_permissions_are_explicit() -> Result<()> {
    let m = Manifest::parse(INFO)?;
    assert!(!m.allows(&Op::Exec {
        command: "hostname".into(),
        stream: false
    }));
    assert!(!m.allows(&Op::ClipboardRead));
    assert!(m.allows(&Op::Session));
    assert!(m.allows(&Op::Cancel));
    for bad in [
        INFO.replace("abi = 5", "abi = 4"),
        INFO.replace("session-info", "../evil"),
        INFO.replace("theme", "unknown"),
        INFO.replace("theme", "timer"),
        format!("{INFO}\ntrusted = true"),
    ] {
        assert!(Manifest::parse(&bad).is_err());
    }
    Ok(())
}

#[test]
fn legacy_grants_are_ignored_without_losing_installed_plugins() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("plugins.sqlite3");
    let legacy = Connection::open(&path)?;
    legacy.execute_batch(
        "CREATE TABLE plugins(
        generation INTEGER PRIMARY KEY AUTOINCREMENT, id TEXT UNIQUE NOT NULL,
        manifest TEXT NOT NULL, wasm BLOB, enabled INTEGER NOT NULL);",
    )?;
    legacy.execute(
        "INSERT INTO plugins(id,manifest,wasm,enabled) VALUES('session-info',?,X'00',1)",
        [INFO],
    )?;
    legacy.execute_batch(
        "CREATE TABLE plugin_grants(
            generation INTEGER NOT NULL REFERENCES plugins(generation) ON DELETE CASCADE,
            scope BLOB NOT NULL, commands BLOB NOT NULL, PRIMARY KEY(generation,scope));
         INSERT INTO plugin_grants VALUES(1,X'00',X'FF');",
    )?;
    drop(legacy);
    let db = Registry::open(&path)?;
    let plugin = db.list()?.remove(0);
    assert_eq!(db.module(&plugin)?, vec![0]);
    assert!(plugin.info.review("hostname", true).is_err());
    Ok(())
}
#[test]
fn registry_persists_and_isolates_installations() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("test.sqlite3");
    let package = |source: String| Package {
        info: Manifest::parse(&source).unwrap(),
        source,
        payload: vec![1],
    };
    let mut db = Registry::open(&path)?;
    assert!(db.list()?.is_empty());
    db.install(package(INFO.into()))?;
    let old = db.list()?.pop().unwrap();
    let read = Op::Get("key".into());
    db.storage(&old, &Op::Put("key".into(), "value".into()))?;
    assert!(
        db.storage(&old, &Op::Put("key".into(), "x".repeat(65537)))
            .is_err()
    );
    db.set_enabled(&old, false)?;
    assert!(db.module(&old).is_err());
    assert!(db.storage(&old, &read).is_err());
    drop(db);
    let mut db = Registry::open(&path)?;
    assert!(db.install(package(INFO.into())).is_err());
    db.install(package(INFO.replace("1.0.0", "1.1.0")))?;
    assert!(db.install(package(INFO.into())).is_err());
    let current = db.list()?.pop().unwrap();
    assert!(!current.enabled);
    db.set_enabled(&current, true)?;
    assert!(db.module(&old).is_err());
    assert!(db.storage(&old, &read).is_err());
    assert_eq!(
        db.storage(&current, &read)?,
        Reply::Value(Some("value".into()))
    );
    db.install(package(INFO.replace("session-info", "test")))?;
    let other = db.list()?.pop().unwrap();
    assert_eq!(db.storage(&other, &read)?, Reply::Value(None));
    db.uninstall(&current)?;
    db.install(package(INFO.into()))?;
    assert_eq!(db.storage(&db.list()?[0], &read)?, Reply::Value(None));
    Ok(())
}

#[cfg(feature = "quickjs")]
#[test]
fn bundled_rename_preserves_state_at_the_same_version() -> Result<()> {
    let old = BundledPlugin {
        manifest: include_str!("../../../../packages/tests/plugin.toml")
            .replace("\"timer\"", "\"storage\""),
        script: "const version = 1;".into(),
        previous_id: None,
    };
    let new = BundledPlugin {
        manifest: old.manifest.replace("tsx-test", "sample"),
        script: "const renamed = true;".into(),
        previous_id: Some("tsx-test".into()),
    };
    let mut db = Registry::open(Path::new(":memory:"))?;
    db.sync_bundled(std::slice::from_ref(&old))?;
    let original = db.list()?.remove(0);
    db.storage(&original, &Op::Put("key".into(), "saved".into()))?;
    db.set_enabled(&original, false)?;
    let mut broken = new.clone();
    broken.script = "const =".into();
    assert!(db.sync_bundled(&[broken]).is_err());
    assert_eq!(db.list()?[0].info.id, "tsx-test");
    db.sync_bundled(std::slice::from_ref(&new))?;
    db.sync_bundled(std::slice::from_ref(&old))?;
    let [renamed] = db.list()?.try_into().unwrap();
    assert_eq!(renamed.info.id, "sample");
    assert!(!renamed.enabled);
    db.set_enabled(&renamed, true)?;
    let active = db.list()?.remove(0);
    assert_eq!(db.module(&active)?, new.script.as_bytes());
    assert_eq!(
        db.storage(&active, &Op::Get("key".into()))?,
        Reply::Value(Some("saved".into()))
    );

    for source in [&old.manifest, &new.manifest] {
        let mut manual = Registry::open(Path::new(":memory:"))?;
        manual.install(Package {
            info: Manifest::parse(source)?,
            source: source.clone(),
            payload: b"const custom = true;".to_vec(),
        })?;
        let before = manual.list()?;
        manual.sync_bundled(std::slice::from_ref(&new))?;
        assert_eq!(manual.list()?, before);
    }

    let mut removed = Registry::open(Path::new(":memory:"))?;
    removed.sync_bundled(&[old])?;
    removed.uninstall(&removed.list()?[0])?;
    removed.sync_bundled(std::slice::from_ref(&new))?;
    removed.sync_bundled(&[new])?;
    assert!(removed.list()?.is_empty());
    Ok(())
}

#[cfg(feature = "quickjs")]
#[test]
fn bundled_upgrades_preserve_user_choices() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("legacy.sqlite3");
    let bundle = |v: u8| {
        let src = include_str!("../../../../packages/tests/plugin.toml")
            .replace("0.1.0", &format!("0.{v}.0"))
            .replace("\"timer\"", "\"storage\"");
        [BundledPlugin {
            manifest: src,
            script: format!("const version = {v};"),
            previous_id: None,
        }]
    };
    let mut db = Registry::open(&path)?;
    let first = bundle(1);
    let invalid = BundledPlugin {
        manifest: first[0].manifest.replace("tsx-test", "broken"),
        script: "const =".into(),
        previous_id: None,
    };
    assert!(db.sync_bundled(&[first[0].clone(), invalid]).is_err());
    assert!(db.list()?.is_empty());
    db.sync_bundled(&first)?;
    let old = db.list()?.remove(0);
    assert!(old.enabled);
    db.storage(&old, &Op::Put("k".into(), "value".into()))?;
    db.set_enabled(&old, false)?;
    drop(db);
    let mut db = Registry::open(&path)?;
    db.sync_bundled(&bundle(2))?;
    let new = db.list()?.remove(0);
    assert!(!new.enabled);
    assert!(new.generation > old.generation);
    db.sync_bundled(&bundle(2))?;
    db.sync_bundled(&first)?;
    assert_eq!(db.list()?, [new.clone()]);
    db.set_enabled(&new, true)?;
    assert_eq!(db.module(&new)?, bundle(2)[0].script.as_bytes());
    assert_eq!(
        db.storage(&new, &Op::Get("k".into()))?,
        Reply::Value(Some("value".into()))
    );
    db.uninstall(&new)?;
    drop(db);
    let mut db = Registry::open(&path)?;
    db.sync_bundled(&bundle(3))?;
    assert!(db.list()?.is_empty());
    let manual = |db: &mut Registry| {
        let source = first[0].manifest.clone();
        db.install(Package {
            info: Manifest::parse(&source)?,
            source,
            payload: b"const custom = true".to_vec(),
        })
    };
    for mut registry in [db, Registry::open(Path::new(":memory:"))?] {
        manual(&mut registry)?;
        let user = registry.list()?.remove(0);
        registry.sync_bundled(&bundle(4))?;
        assert_eq!(registry.list()?, [user]);
    }
    Ok(())
}

#[test]
fn invalid_module_rejected_before_install() -> Result<()> {
    let dir = tempfile::tempdir()?;
    fs::write(dir.path().join("plugin.toml"), INFO)?;
    fs::write(dir.path().join("plugin.wasm"), b"invalid")?;
    assert!(Package::read(dir.path()).is_err());
    Ok(())
}

#[test]
fn old_moduleless_rows_disappear_without_touching_local_modules() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("legacy.sqlite3");
    let mut db = Registry::open(&path)?;
    db.install(Package {
        info: Manifest::parse(INFO)?,
        source: INFO.into(),
        payload: vec![2],
    })?;
    let local = db.list()?.remove(0);
    db.storage(&local, &Op::Put("saved".into(), "ok".into()))?;
    db.0.execute(
        "INSERT INTO plugins(id,manifest,enabled) VALUES('legacy','old',1)",
        [],
    )?;
    drop(db);
    let mut db = Registry::open(&path)?;
    assert_eq!(db.list()?, vec![local.clone()]);
    assert_eq!(db.module(&local)?, vec![2]);
    assert_eq!(
        db.storage(&local, &Op::Get("saved".into()))?,
        Reply::Value(Some("ok".into()))
    );
    Ok(())
}

#[test]
fn commands_require_declared_templates_and_click_rules_take_priority() -> Result<()> {
    let src = format!(
        "{}\ntoolbar=true\nicon='cube'\n[commands]\nreuse=['info','logs {{hex}}']\nclick=['change {{hex}}']",
        INFO.replace("\"timer\"", "\"ssh.exec\"")
    );
    let m = Manifest::parse(&src)?;
    assert!(m.toolbar);
    let overlap = Manifest::parse(&src.replace("click=[", "click=['info',"))?;
    assert!(overlap.review("info", false).is_err());
    overlap.review("info", true)?;
    let legacy = Manifest::parse(&INFO.replace("\"timer\"", "\"ssh.exec\""))?;
    assert!(legacy.review("info", true).is_err());
    m.review("info", false)?;
    m.review("logs a3", false)?;
    m.review("change ab", true)?;
    assert!(m.review("change ab", false).is_err());
    for command in ["logs ", "logs ab; true", "info\n", "other"] {
        assert!(m.review(command, true).is_err())
    }
    for bad in [
        src.replace("cube", "../file"),
        src.replace("cube", "path:M10<svg>"),
        src.replace("reuse", "trusted"),
        src.replace("true", "1"),
        src.replace("ssh.exec", "timer"),
    ] {
        assert!(Manifest::parse(&bad).is_err());
    }
    Ok(())
}
