use super::{HostsPage, style::*};
use crate::theme::palette;
use crate::ui::{col, row};
use anyhow::Context as _;
use gpui::{prelude::*, *};
use std::{fs::File, io::Read, path::PathBuf};
use terust_import::Preview;

pub(super) struct HostImport {
    focus: FocusHandle,
    parsing: Option<Task<()>>,
    preview: Option<Preview>,
    chosen: Vec<bool>,
    error: Option<String>,
}

impl HostsPage {
    pub(super) fn show_import(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if !self.finish_group(w, cx) {
            return;
        }
        if self.editor.is_some() {
            self.close_editor(w, cx);
            if self.editor.is_some() {
                return;
            }
        }
        let focus = cx.focus_handle();
        focus.focus(w);
        self.host_import = Some(HostImport {
            focus,
            parsing: None,
            preview: None,
            chosen: Vec::new(),
            error: None,
        });
        cx.notify();
    }

    pub(super) fn close_import(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.host_import = None;
        self.results_focus.focus(w);
        cx.notify();
    }

    fn choose_import(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(import) = &mut self.host_import else {
            return;
        };
        let selected = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose CSV".into()),
        });
        import.parsing = Some(cx.spawn_in(w, async move |page, cx| {
            let result = selected
                .await
                .context("Choose an import file")
                .and_then(|paths| Ok(paths?));
            let _ = page.update_in(cx, |page, w, cx| match result {
                Ok(Some(paths)) if !paths.is_empty() => page.read_import(paths[0].clone(), w, cx),
                Ok(_) => {
                    if let Some(import) = &mut page.host_import {
                        import.parsing = None;
                    }
                    cx.notify();
                }
                Err(error) => {
                    if let Some(import) = &mut page.host_import {
                        import.error = Some(error.to_string());
                        import.parsing = None;
                    }
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    fn read_import(&mut self, path: PathBuf, w: &mut Window, cx: &mut Context<Self>) {
        let Some(import) = &mut self.host_import else {
            return;
        };
        import.preview = None;
        import.error = None;
        let parse = cx.background_executor().spawn(async move {
            let file = File::open(path).context("Open the CSV file")?;
            anyhow::ensure!(
                file.metadata()?.len() <= 16 * 1024 * 1024,
                "Choose a CSV file under 16 MiB."
            );
            terust_import::hosts_csv(file.take(16 * 1024 * 1024))
        });
        import.parsing = Some(cx.spawn_in(w, async move |page, cx| {
            let result = parse.await;
            let _ = page.update(cx, |page, cx| {
                if let Some(import) = &mut page.host_import {
                    match result {
                        Ok(preview) => {
                            import.chosen = vec![true; preview.hosts.len()];
                            import.preview = Some(preview);
                        }
                        Err(error) => import.error = Some(error.to_string()),
                    }
                    import.parsing = None;
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    fn commit_import(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(import) = &mut self.host_import else {
            return;
        };
        let Some(preview) = &import.preview else {
            return;
        };
        let hosts = preview
            .hosts
            .iter()
            .zip(&import.chosen)
            .filter_map(|(host, chosen)| chosen.then_some(host));
        match self.vault.import_hosts(hosts) {
            Ok(_) => {
                self.close_import(w, cx);
                self.refresh_library(cx);
            }
            Err(error) => {
                import.error = Some(error.to_string());
                cx.notify();
            }
        }
    }
}

impl HostImport {
    pub(super) fn render(&self, cx: &mut Context<HostsPage>) -> impl IntoElement {
        let title = "Import from CSV to your vault";
        deferred(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .track_focus(&self.focus)
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x19203370))
                .child(
                    section()
                        .w(px(620.))
                        .max_w(relative(0.9))
                        .max_h(relative(0.88))
                        .child(heading(title))
                        .when_some(self.error.as_ref(), |panel, error| {
                            panel.child(div().text_color(rgb(palette().error)).child(error.clone()))
                        })
                        .map(|panel| {
                            if let Some(preview) = &self.preview {
                                panel.child(self.preview(preview, cx))
                            } else {
                                panel.child(
                                    col()
                                        .id("drop-csv")
                                        .gap_2()
                                        .py_6()
                                        .items_center()
                                        .border_1()
                                        .rounded_lg()
                                        .border_color(rgb(palette().line))
                                        .child(if self.parsing.is_some() {
                                            "Reading file…"
                                        } else {
                                            "Drag and drop a CSV file here"
                                        })
                                        .when(self.parsing.is_none(), |body| {
                                            body.child(
                                                action("choose-csv", "Choose file").on_click(
                                                    cx.listener(|page, _, w, cx| {
                                                        page.choose_import(w, cx)
                                                    }),
                                                ),
                                            )
                                        })
                                        .on_drop(cx.listener(
                                            |page, paths: &ExternalPaths, w, cx| {
                                                if let Some(path) = paths.paths().first() {
                                                    page.read_import(path.clone(), w, cx);
                                                }
                                            },
                                        )),
                                )
                            }
                        })
                        .child(
                            row()
                                .gap_2()
                                .justify_between()
                                .child(action("close-import", "Later").on_click(
                                    cx.listener(|page, _, w, cx| page.close_import(w, cx)),
                                ))
                                .when(self.preview.is_some(), |bar| {
                                    bar.child(
                                        row()
                                            .gap_2()
                                            .child(action("choose-another-csv", "Back").on_click(
                                                cx.listener(|page, _, _, cx| {
                                                    if let Some(import) = &mut page.host_import {
                                                        import.preview = None;
                                                        import.error = None;
                                                        cx.notify();
                                                    }
                                                }),
                                            ))
                                            .child(
                                                action("commit-import", "Import")
                                                    .when(self.chosen.contains(&true), |button| {
                                                        button
                                                            .bg(rgb(BLUE))
                                                            .text_color(rgb(0xffffff))
                                                            .on_click(cx.listener(
                                                                |page, _, w, cx| {
                                                                    page.commit_import(w, cx)
                                                                },
                                                            ))
                                                    })
                                                    .when(!self.chosen.contains(&true), |button| {
                                                        button.text_color(rgb(palette().muted))
                                                    }),
                                            ),
                                    )
                                }),
                        ),
                ),
        )
        .with_priority(2)
    }

    fn preview(&self, preview: &Preview, cx: &mut Context<HostsPage>) -> impl IntoElement {
        col()
            .gap_1()
            .id("import-preview")
            .overflow_y_scroll()
            .min_h_0()
            .max_h(px(400.))
            .child(heading("Hosts"))
            .children(preview.hosts.iter().enumerate().map(|(index, host)| {
                let chosen = self.chosen[index];
                row()
                    .id(("import-host", index))
                    .gap_2()
                    .h(px(35.))
                    .px_2()
                    .bg(rgb(palette().hover))
                    .rounded_md()
                    .cursor_pointer()
                    .child(if chosen { "✓" } else { "□" })
                    .child(host.profile.label.clone())
                    .child(
                        div()
                            .text_color(rgb(palette().muted))
                            .child(host.profile.target.endpoint.to_string()),
                    )
                    .on_click(cx.listener(move |page, _, _, cx| {
                        if let Some(import) = &mut page.host_import
                            && let Some(chosen) = import.chosen.get_mut(index)
                        {
                            *chosen = !*chosen;
                            cx.notify();
                        }
                    }))
            }))
            .children(preview.messages.iter().map(|warning| {
                div()
                    .text_color(rgb(palette().muted))
                    .child(warning.clone())
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::HostsPage;
    use gpui::{AppContext, Modifiers, TestAppContext, VisualTestContext};
    use gpui_component::Root;
    use terust_vault::Vault;

    #[gpui::test]
    fn import_preview_is_cancellable_and_keeps_duplicate_hosts(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("test.csv");
        std::fs::write(&file,
            "Groups,Label,Tags,Hostname/IP,Protocol,Port,Username,Password\nParent/QA,Mirror,lab,example.test,ssh,2224,qa,\nParent/QA,Mirror,lab,example.test,ssh,2224,qa,\n,Invalid,,,ssh,22,qa,\n",
        ).unwrap();
        let vault = Vault::open(std::path::Path::new(":memory:")).unwrap();
        cx.update(gpui_component::init);
        let mut page = None;
        let (_, w) = cx.add_window_view(|w, cx| {
            let hosts = cx.new(|cx| HostsPage::new(vault.clone(), vec![], vec![], w, cx));
            page = Some(hosts.clone());
            Root::new(hosts, w, cx)
        });
        let page = page.unwrap();
        let read = |w: &mut VisualTestContext| {
            w.update(|w, cx| {
                page.update(cx, |page, cx| {
                    page.show_import(w, cx);
                    page.read_import(file.clone(), w, cx);
                })
            });
            w.run_until_parked();
            w.update(|_, cx| {
                let preview = page
                    .read(cx)
                    .host_import
                    .as_ref()
                    .unwrap()
                    .preview
                    .as_ref()
                    .unwrap();
                assert_eq!(preview.hosts.len(), 2);
                assert_eq!(preview.messages.len(), 1);
            });
        };
        read(w);
        w.simulate_keystrokes("escape");
        assert!(vault.hosts().unwrap().is_empty());
        read(w);
        let at = w.debug_bounds("commit-import").unwrap().center();
        w.simulate_click(at, Modifiers::default());
        w.run_until_parked();
        let hosts = vault.hosts().unwrap();
        assert_eq!(hosts.len(), 2);
        assert_ne!(hosts[0].id, hosts[1].id);
        assert_eq!(hosts[0].profile, hosts[1].profile);
        assert_eq!(
            vault.host_groups().unwrap()[1].parent.as_deref(),
            Some("Parent")
        );
        assert_eq!(vault.host_tags().unwrap()[&hosts[1].id], ["lab"]);
    }
}
