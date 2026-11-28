//! Authentication and Git configuration in the Preferences dialog.
use super::{
    App,
    overlays::{Overlay, dialog, label},
    theme::Theme,
    widgets::{self, Button},
};
use crate::{
    credentials,
    model::{AppError, IdentityProfile, Preferences, Result},
    settings::{self, ConfigKey},
    ssh,
    workspace::Workspace,
};
use eframe::egui::{self, Id, Ui};
use std::{
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool, mpsc},
};

pub struct Form {
    general: Preferences,
    section: usize,
    https_host: String,
    username: String,
    token: String,
    ssh_host: String,
    ssh_path: String,
    public_key: String,
    agent: String,
    identity: IdentityProfile,
    config_local: bool,
    config_key: ConfigKey,
    config_value: String,
    config_current: Option<String>,
    config_loaded: bool,
    work: Option<mpsc::Receiver<Result<Outcome>>>,
    feedback: Option<(String, bool)>,
}

enum Outcome {
    Preferences(Box<Preferences>, &'static str),
    PublicKey(String),
    Generated(PathBuf, String),
    Agent(&'static str),
    Config(Option<String>),
    Applied,
}

impl Form {
    pub fn new(general: Preferences) -> Self {
        Self {
            general,
            section: 0,
            https_host: String::new(),
            username: String::new(),
            token: String::new(),
            ssh_host: String::new(),
            ssh_path: String::new(),
            public_key: String::new(),
            agent: String::new(),
            identity: IdentityProfile::default(),
            config_local: false,
            config_key: ConfigKey::DefaultBranch,
            config_value: String::new(),
            config_current: None,
            config_loaded: false,
            work: None,
            feedback: None,
        }
    }

    fn start(&mut self, app: &App, job: impl FnOnce(&Workspace) -> Result<Outcome> + Send + 'static) {
        let workspace = app.runner.workspace.clone();
        let ctx = app.runner.ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.feedback = None;
        self.work = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(job(&workspace));
            ctx.request_repaint();
        });
    }

    fn poll(&mut self, app: &mut App) {
        let Some(work) = &self.work else { return };
        let result = match work.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err(AppError::new("settings", "The settings operation stopped.")),
        };
        self.work = None;
        match result {
            Ok(Outcome::Preferences(prefs, message)) => {
                app.prefs = *prefs;
                self.feedback = Some((message.into(), false));
            }
            Ok(Outcome::Generated(private, public)) => {
                self.ssh_path = private.to_string_lossy().into_owned();
                self.public_key = public;
                self.feedback = Some(("Key generated. Save the mapping to use it for this host.".into(), false));
            }
            Ok(Outcome::PublicKey(key)) => self.public_key = key,
            Ok(Outcome::Agent(status)) => self.agent = status.into(),
            Ok(Outcome::Config(value)) => {
                self.config_value = value.clone().unwrap_or_default();
                self.config_current = value;
                self.config_loaded = true;
            }
            Ok(Outcome::Applied) => self.feedback = Some(("Identity applied to this repository.".into(), false)),
            Err(error) => self.feedback = Some((error.message, true)),
        }
    }

    fn edit_preferences(
        &mut self,
        app: &App,
        edit: impl FnOnce(&mut Preferences) -> Result<()> + Send + 'static,
        message: &'static str,
    ) {
        self.start(app, move |workspace| {
            let store = workspace.store.lock().unwrap();
            let mut prefs = store.preferences();
            edit(&mut prefs)?;
            store.save_preferences(&prefs)?;
            Ok(Outcome::Preferences(Box::new(prefs), message))
        });
    }
}

pub fn show(app: &mut App, ctx: &egui::Context, t: &Theme, mut form: Box<Form>) {
    form.poll(app);
    let mut back = false;
    let closed = dialog(ctx, t, "git-settings", "Git settings", 520.0, |ui| {
        ui.add_enabled_ui(form.work.is_none(), |ui| {
            if let Some(section) = widgets::segmented(
                ui,
                t,
                Id::unique("git-settings-section"),
                &["HTTPS", "SSH", "Identity", "Git config"],
                form.section,
            ) {
                form.section = section;
                form.feedback = None;
                form.config_loaded = false;
            }
        });
        ui.add_space(8.0);
        egui::ScrollArea::vertical()
            .max_height((ctx.content_rect().height() - 200.0).max(100.0))
            .show(ui, |ui| {
                ui.add_enabled_ui(form.work.is_none(), |ui| match form.section {
                    0 => https(ui, t, app, &mut form),
                    1 => ssh_settings(ui, t, app, &mut form),
                    2 => identity(ui, t, app, &mut form),
                    _ => config(ui, t, app, &mut form),
                });
            });
        if form.work.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Working…");
            });
        }
        if let Some((message, error)) = &form.feedback {
            ui.colored_label(if *error { ui.visuals().error_fg_color } else { t.text2 }, message);
        }
        ui.separator();
        back = Button::new("Back to Preferences")
            .enabled(form.work.is_none())
            .show(ui, t)
            .clicked();
    });
    if (back || closed) && form.work.is_none() {
        form.general.https_hosts.clone_from(&app.prefs.https_hosts);
        form.general.ssh_keys.clone_from(&app.prefs.ssh_keys);
        form.general.identities.clone_from(&app.prefs.identities);
        app.overlay = Overlay::Settings(Box::new(form.general));
    } else {
        app.overlay = Overlay::GitSettings(form);
    }
}

fn field(ui: &mut Ui, t: &Theme, title: &str, value: &mut String, hint: &str, secret: bool) -> bool {
    label(ui, t, title);
    widgets::field(
        ui,
        t,
        Id::unique(("git-setting", title)),
        value,
        hint,
        None,
        ui.available_width(),
        30.0,
        secret,
    )
    .changed()
}

fn saved(ui: &mut Ui, id: &str, title: &str, items: impl Iterator<Item = String>) -> Option<String> {
    let mut selected = None;
    egui::ComboBox::from_id_salt(id).selected_text(title).show_ui(ui, |ui| {
        for item in items {
            if ui.selectable_label(false, &item).clicked() {
                selected = Some(item);
            }
        }
    });
    selected
}

fn https(ui: &mut Ui, t: &Theme, app: &App, form: &mut Form) {
    ui.label("Save an access token for a specific HTTPS host in your OS keychain.");
    if let Some(host) = saved(
        ui,
        "https-hosts",
        "Saved HTTPS hosts",
        app.prefs.https_hosts.iter().cloned(),
    ) {
        form.https_host = host;
        form.username.clear();
        form.token.clear();
    }
    field(ui, t, "HTTPS host", &mut form.https_host, "github.com", false);
    field(ui, t, "Username", &mut form.username, "Git account username", false);
    field(ui, t, "Access token", &mut form.token, "", true);
    let host = credentials::https_host(&form.https_host);
    ui.horizontal(|ui| {
        if Button::new("Save token")
            .primary(true)
            .enabled(host.is_ok() && !form.username.trim().is_empty() && !form.token.is_empty())
            .show(ui, t)
            .clicked()
            && let Ok(host) = &host
        {
            let host = host.clone();
            let user = form.username.trim().to_owned();
            let token = std::mem::take(&mut form.token);
            form.edit_preferences(
                app,
                move |prefs| {
                    credentials::save(&host, user, token)?;
                    if !prefs.https_hosts.contains(&host) {
                        prefs.https_hosts.push(host);
                        prefs.https_hosts.sort();
                    }
                    Ok(())
                },
                "Token saved to the OS keychain.",
            );
        }
        if Button::new("Remove token")
            .enabled(host.as_ref().is_ok_and(|host| app.prefs.https_hosts.contains(host)))
            .show(ui, t)
            .clicked()
            && let Ok(host) = host
        {
            form.token.clear();
            form.edit_preferences(
                app,
                move |prefs| {
                    credentials::remove(&host)?;
                    prefs.https_hosts.retain(|saved| saved != &host);
                    Ok(())
                },
                "Token removed.",
            );
        }
    });
}

fn ssh_settings(ui: &mut Ui, t: &Theme, app: &App, form: &mut Form) {
    if let Some(host) = saved(ui, "ssh-hosts", "Saved SSH hosts", app.prefs.ssh_keys.keys().cloned()) {
        form.ssh_path.clone_from(&app.prefs.ssh_keys[&host]);
        form.ssh_host = host;
        form.public_key.clear();
    }
    field(ui, t, "SSH host or alias", &mut form.ssh_host, "git.example.com", false);
    if field(
        ui,
        t,
        "Private key file",
        &mut form.ssh_path,
        "Choose an existing key or generate one",
        false,
    ) {
        form.public_key.clear();
    }
    ui.horizontal_wrapped(|ui| {
        if Button::new("Browse…").show(ui, t).clicked()
            && let Some(path) = rfd::FileDialog::new().set_title("Choose SSH private key").pick_file()
        {
            form.ssh_path = path.to_string_lossy().into_owned();
            form.public_key.clear();
        }
        if Button::new("Generate key…").show(ui, t).clicked() {
            form.start(app, |ws| {
                let git = ws.git(
                    &std::env::current_dir()?,
                    Arc::new(AtomicBool::new(false)),
                    Arc::new(|_| {}),
                );
                let (private, public) = ssh::generate_key(&git)?;
                Ok(Outcome::Generated(private, public))
            });
        }
        if Button::new("Show public key")
            .enabled(!form.ssh_path.is_empty())
            .show(ui, t)
            .clicked()
        {
            let path = form.ssh_path.trim().to_owned();
            form.start(app, move |_| {
                ssh::public_key(&ssh::key_path(&path)?).map(Outcome::PublicKey)
            });
        }
        if Button::new("Check SSH agent").show(ui, t).clicked() {
            form.start(app, |_| ssh::agent_status().map(Outcome::Agent));
        }
    });
    if !form.agent.is_empty() {
        ui.label(&form.agent);
    }
    if !form.public_key.is_empty() {
        ui.add(egui::Label::new(egui::RichText::new(&form.public_key).monospace()).wrap());
        if Button::new("Copy public key").show(ui, t).clicked() {
            ui.ctx().copy_text(form.public_key.clone());
        }
    }
    let host = credentials::host(&form.ssh_host);
    ui.horizontal(|ui| {
        if Button::new("Save SSH mapping")
            .primary(true)
            .enabled(host.is_ok() && !form.ssh_path.is_empty())
            .show(ui, t)
            .clicked()
            && let Ok(host) = &host
        {
            let host = host.clone();
            let path = form.ssh_path.trim().to_owned();
            form.edit_preferences(
                app,
                move |prefs| {
                    ssh::key_path(&path)?;
                    prefs.ssh_keys.insert(host, path);
                    Ok(())
                },
                "SSH mapping saved.",
            );
        }
        if Button::new("Remove mapping")
            .enabled(host.as_ref().is_ok_and(|host| app.prefs.ssh_keys.contains_key(host)))
            .show(ui, t)
            .clicked()
            && let Ok(host) = host
        {
            form.edit_preferences(
                app,
                move |prefs| {
                    prefs.ssh_keys.remove(&host);
                    Ok(())
                },
                "SSH mapping removed.",
            );
        }
    });
}

fn identity(ui: &mut Ui, t: &Theme, app: &App, form: &mut Form) {
    if let Some(selected) = saved(
        ui,
        "identity-profiles",
        "Saved identities",
        app.prefs.identities.iter().map(|p| p.label.clone()),
    ) && let Some(profile) = app.prefs.identities.iter().find(|p| p.label == selected)
    {
        form.identity = profile.clone();
    }
    field(ui, t, "Profile name", &mut form.identity.label, "Work", false);
    field(ui, t, "Commit author name", &mut form.identity.name, "", false);
    field(ui, t, "Commit author email", &mut form.identity.email, "", false);
    field(
        ui,
        t,
        "Signing key",
        &mut form.identity.signing_key,
        "Optional key ID or SSH key path",
        false,
    );
    let profile = IdentityProfile {
        label: form.identity.label.trim().into(),
        name: form.identity.name.trim().into(),
        email: form.identity.email.trim().into(),
        signing_key: form.identity.signing_key.trim().into(),
    };
    let valid = settings::validate_identity(&profile.name, &profile.email, &profile.signing_key).is_ok();
    let repo = app.tab().filter(|tab| tab.can_write()).map(|tab| tab.info.id.clone());
    ui.horizontal_wrapped(|ui| {
        if Button::new("Save profile")
            .enabled(valid && !profile.label.is_empty())
            .show(ui, t)
            .clicked()
        {
            let profile = profile.clone();
            form.edit_preferences(
                app,
                move |prefs| {
                    prefs.identities.retain(|item| item.label != profile.label);
                    prefs.identities.push(profile);
                    prefs.identities.sort_by(|a, b| a.label.cmp(&b.label));
                    Ok(())
                },
                "Identity profile saved.",
            );
        }
        if Button::new("Apply to repository")
            .primary(true)
            .enabled(valid && repo.is_some())
            .show(ui, t)
            .clicked()
            && let Some(repo) = repo
        {
            let profile = profile.clone();
            form.start(app, move |ws| {
                ws.apply_identity_profile(&repo, &profile).map(|_| Outcome::Applied)
            });
        }
        if Button::new("Remove profile")
            .enabled(app.prefs.identities.iter().any(|item| item.label == profile.label))
            .show(ui, t)
            .clicked()
        {
            form.identity = IdentityProfile::default();
            form.edit_preferences(
                app,
                move |prefs| {
                    prefs.identities.retain(|item| item.label != profile.label);
                    Ok(())
                },
                "Identity profile removed.",
            );
        }
    });
}

fn config(ui: &mut Ui, t: &Theme, app: &App, form: &mut Form) {
    let repo = app.tab().map(|tab| tab.info.id.clone());
    let old_scope = form.config_local;
    let old_key = form.config_key;
    if repo.is_none() {
        form.config_local = false;
    }
    ui.horizontal(|ui| {
        // Without a repository only the global scope exists.
        let scopes: &[(bool, &str)] = if repo.is_some() {
            &[(false, "Global"), (true, "Repository")]
        } else {
            &[(false, "Global")]
        };
        widgets::choice(
            ui,
            t,
            ui.make_persistent_id("config-scope"),
            &mut form.config_local,
            scopes,
        );
        egui::ComboBox::from_id_salt("config-key")
            .selected_text(form.config_key.name())
            .show_ui(ui, |ui| {
                for key in ConfigKey::ALL {
                    ui.selectable_value(&mut form.config_key, key, key.name());
                }
            });
    });
    let key = form.config_key;
    let repo = repo.filter(|_| form.config_local);
    let can_edit = !form.config_local || app.tab().is_some_and(|tab| tab.can_write());
    if old_scope != form.config_local
        || old_key != key
        || (!form.config_loaded && form.feedback.is_none() && form.work.is_none())
    {
        form.config_loaded = false;
        form.start(app, move |ws| {
            ws.git_config(repo.as_deref(), key, None).map(Outcome::Config)
        });
        return;
    }
    if !form.config_loaded {
        if form.work.is_none() && Button::new("Retry").show(ui, t).clicked() {
            form.feedback = None;
        }
        return;
    }
    let choices = key.choices();
    if choices.is_empty() {
        field(
            ui,
            t,
            "Value",
            &mut form.config_value,
            "Unset at this scope",
            key == ConfigKey::Proxy,
        );
    } else if let Some(value) = saved(
        ui,
        "config-values",
        if form.config_value.is_empty() {
            "Unset at this scope"
        } else {
            &form.config_value
        },
        choices.iter().map(|value| (*value).into()),
    ) {
        form.config_value = value;
    }
    if !can_edit {
        ui.label("Trust this working repository to edit its local config.");
    }
    ui.horizontal(|ui| {
        if Button::new("Save value")
            .primary(true)
            .enabled(
                can_edit && !form.config_value.is_empty() && form.config_current.as_ref() != Some(&form.config_value),
            )
            .show(ui, t)
            .clicked()
        {
            let value = form.config_value.clone();
            let repo = repo.clone();
            form.start(app, move |ws| {
                ws.git_config(repo.as_deref(), key, Some(Some(&value)))
                    .map(Outcome::Config)
            });
        }
        if Button::new("Unset value")
            .enabled(can_edit && form.config_current.is_some())
            .show(ui, t)
            .clicked()
        {
            form.start(app, move |ws| {
                ws.git_config(repo.as_deref(), key, Some(None)).map(Outcome::Config)
            });
        }
    });
}
