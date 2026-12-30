//! `Decks`: the signed-in account's decks and columns for QML — add, edit,
//! remove, reorder; the column builder's form; share and import columns.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        /// [{id, name, icon (as chosen), path | emoji | initials (what to draw), columns: [{id, title, subtitle, key, shareable, shared, synced, imported}]}]
        #[qproperty(QString, decks_json, cxx_name = "decksJson", READ, NOTIFY = changed)]
        #[qproperty(i32, active, READ, NOTIFY = changed)]
        /// True once this account's decks have been read.
        #[qproperty(bool, loaded, READ, NOTIFY = changed)]
        #[qproperty(bool, busy, READ, NOTIFY = busy_changed)]
        /// The assistant is building a column.
        #[qproperty(bool, thinking, READ, NOTIFY = busy_changed)]
        /// Which assistant builds columns ("" if none is set up).
        #[qproperty(QString, assistant, READ, NOTIFY = busy_changed)]
        /// The last import preview: {ok, error, title, description, author,
        /// sources: [summary], relays, form}
        #[qproperty(QString, import_json, cxx_name = "importJson", READ, NOTIFY = busy_changed)]
        /// Columns shared by people you follow: [{naddr, title, summary, author_name, at}].
        #[qproperty(QString, shared_json, cxx_name = "sharedJson", READ, NOTIFY = busy_changed)]
        /// Content discovery DVMs (NIP-90): [{npub, name, about, picture, followed_by}].
        #[qproperty(QString, dvms_json, cxx_name = "dvmsJson", READ, NOTIFY = busy_changed)]
        #[qproperty(QString, rankings_json, cxx_name = "rankingsJson", READ, NOTIFY = busy_changed)]
        /// First run for this account here: ask "What do you want to see?".
        #[qproperty(bool, welcome, READ, NOTIFY = changed)]
        /// Hashtags your follows use most (JSON array), for its suggestions.
        #[qproperty(QString, welcome_tags, cxx_name = "welcomeTags", READ, NOTIFY = changed)]
        type Decks = super::DecksRust;

        #[qsignal]
        fn changed(self: Pin<&mut Decks>);
        #[qsignal]
        #[cxx_name = "busyChanged"]
        fn busy_changed(self: Pin<&mut Decks>);
        /// A share finished: the naddr, or an error message.
        #[qsignal]
        fn shared(self: Pin<&mut Decks>, ok: bool, text: QString);
        /// Saving a column from the builder failed, with why.
        #[qsignal]
        #[cxx_name = "formError"]
        fn form_error(self: Pin<&mut Decks>, message: QString);
        /// The assistant built a column form: (form JSON, explanation).
        #[qsignal]
        fn compiled(self: Pin<&mut Decks>, form_json: QString, explanation: QString);
        /// A column was saved (builder can close).
        #[qsignal]
        #[cxx_name = "formSaved"]
        fn form_saved(self: Pin<&mut Decks>);

        /// Read this account's decks (call on sign-in and account switch).
        #[qinvokable]
        fn reload(self: Pin<&mut Decks>);
        /// Look again at which assistant program Lenore runs on (after
        /// Settings › Lenore changes, here or on another device).
        #[qinvokable]
        #[cxx_name = "refreshAssistant"]
        fn refresh_assistant(self: Pin<&mut Decks>);
        /// The welcome prompt was answered or skipped.
        #[qinvokable]
        #[cxx_name = "dismissWelcome"]
        fn dismiss_welcome(self: Pin<&mut Decks>);
        #[qinvokable]
        #[cxx_name = "setActive"]
        fn set_active(self: Pin<&mut Decks>, index: i32);
        #[qinvokable]
        #[cxx_name = "addDeck"]
        fn add_deck(self: Pin<&mut Decks>, name: &QString);
        /// A new deck with these columns: [{feed, title, subtitle}].
        #[qinvokable]
        #[cxx_name = "addDashboard"]
        fn add_dashboard(self: Pin<&mut Decks>, name: &QString, columns_json: &QString);
        #[qinvokable]
        #[cxx_name = "renameDeck"]
        fn rename_deck(self: Pin<&mut Decks>, index: i32, name: &QString);
        /// `icon`: "icon:<name>" (see `iconsJson`), "emoji:<emoji>",
        /// "initials", or "" for automatic.
        #[qinvokable]
        #[cxx_name = "setDeckIcon"]
        fn set_deck_icon(self: Pin<&mut Decks>, id: &QString, icon: &QString);
        /// Line icons for decks matching `query`: [{icon, label, path}].
        #[qinvokable]
        #[cxx_name = "iconsJson"]
        fn icons_json(self: &Decks, query: &QString) -> QString;
        #[qinvokable]
        #[cxx_name = "removeDeck"]
        fn remove_deck(self: Pin<&mut Decks>, index: i32);
        /// Add a built-in column ("notes", "hashtag:rust", "search:…") to the active deck.
        #[qinvokable]
        #[cxx_name = "addBuiltin"]
        fn add_builtin(self: Pin<&mut Decks>, feed: &QString, title: &QString, subtitle: &QString);
        /// Remove a column; `unshare` also deletes its shared event.
        #[qinvokable]
        #[cxx_name = "removeColumn"]
        fn remove_column(self: Pin<&mut Decks>, id: &QString, unshare: bool);
        #[qinvokable]
        #[cxx_name = "moveColumn"]
        fn move_column(self: Pin<&mut Decks>, id: &QString, delta: i32);
        /// The builder form for a column (empty id = a new column), as JSON.
        #[qinvokable]
        #[cxx_name = "formFor"]
        fn form_for(self: &Decks, id: &QString) -> QString;
        /// What changes between two column forms: a JSON list of lines.
        #[qinvokable]
        #[cxx_name = "formDiff"]
        fn form_diff(self: &Decks, before: &QString, after: &QString) -> QString;
        /// A preset's form: "notes", "hashtag", "pow", "people", "list", "search".
        #[qinvokable]
        #[cxx_name = "presetForm"]
        fn preset_form(self: &Decks, preset: &QString) -> QString;
        /// Save the builder form: a new column (empty id) or an edit. Editing
        /// an imported column stops syncing it.
        #[qinvokable]
        #[cxx_name = "saveForm"]
        fn save_form(self: Pin<&mut Decks>, id: &QString, form_json: &QString);
        #[qinvokable]
        #[cxx_name = "shareColumn"]
        fn share_column(self: Pin<&mut Decks>, id: &QString);
        /// Fetch a shared column or spell for preview (see importJson).
        #[qinvokable]
        #[cxx_name = "previewImport"]
        fn preview_import(self: Pin<&mut Decks>, link: &QString);
        /// Add the previewed column to the active deck.
        /// Ask the assistant for a column ("" current = new; else refine it).
        /// Answers with `compiled` or `formError`; `thinking` while it works.
        #[qinvokable]
        fn compile(self: Pin<&mut Decks>, request: &QString, current_json: &QString);
        /// Load columns shared by people you follow into sharedJson.
        #[qinvokable]
        #[cxx_name = "loadShared"]
        fn load_shared(self: Pin<&mut Decks>);
        #[qinvokable]
        #[cxx_name = "loadDvms"]
        fn load_dvms(self: Pin<&mut Decks>);

        /// Look up published rankings (rankingsJson: "" while looking).
        #[qinvokable]
        #[cxx_name = "loadRankings"]
        fn load_rankings(self: Pin<&mut Decks>);
        /// Read one that was picked; rankingsJson loses it if it's incomplete.
        #[qinvokable]
        #[cxx_name = "pickRanking"]
        fn pick_ranking(self: Pin<&mut Decks>, id: &QString);
        #[qinvokable]
        #[cxx_name = "addImported"]
        fn add_imported(self: Pin<&mut Decks>, keep_in_sync: bool);
        #[qinvokable]
        #[cxx_name = "setKeepInSync"]
        fn set_keep_in_sync(self: Pin<&mut Decks>, id: &QString, on: bool);
        /// Take a synced column's waiting update (it adds relays; you've
        /// been shown which).
        #[qinvokable]
        #[cxx_name = "acceptColumnUpdate"]
        fn accept_column_update(self: Pin<&mut Decks>, id: &QString);
        /// Show a column as another of your saved accounts ("" = the active one).
        #[qinvokable]
        #[cxx_name = "setColumnAccount"]
        fn set_column_account(self: Pin<&mut Decks>, id: &QString, pubkey_hex: &QString);
    }

    impl cxx_qt::Threading for Decks {}
    impl cxx_qt::Initialize for Decks {}
}

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use nm_core::colform::ColumnForm;
use nm_core::deck_icons;
use nm_core::decks::{Column, Deck, Decks, Imported, builtin_spec, new_id};
use nm_core::feedspec::presets;
use serde_json::json;

use crate::app;

#[derive(Default)]
pub struct DecksRust {
    decks_json: QString,
    active: i32,
    loaded: bool,
    busy: bool,
    import_json: QString,
    shared_json: QString,
    dvms_json: QString,
    rankings_json: QString,
    thinking: bool,
    assistant: QString,
    welcome: bool,
    welcome_tags: QString,
    state: Option<Decks>,
    imported: Option<Imported>,
}

fn decks_json(d: &Decks) -> String {
    let decks: Vec<_> = d
        .decks
        .iter()
        .map(|deck| {
            let (path, emoji, initials) = match deck_icons::shown(&deck.name, &deck.icon) {
                deck_icons::Shown::Line(i) => (i.path, String::new(), String::new()),
                deck_icons::Shown::Emoji(e) => ("", e, String::new()),
                deck_icons::Shown::Initials(letters) => ("", String::new(), letters),
            };
            json!({
                "id": deck.id,
                "name": deck.name,
                "icon": deck.icon,
                "path": path,
                "emoji": emoji,
                "initials": initials,
                "columns": deck.columns.iter().map(|c| json!({
                    "id": c.id,
                    "title": c.title,
                    "subtitle": c.subtitle,
                    "key": c.feed_key(),
                    "shareable": c.as_spec().is_some(),
                    "shared": c.shared.is_some(),
                    "imported": c.origin.is_some(),
                    "synced": c.origin.as_ref().is_some_and(|o| o.keep_in_sync),
                    "held": c.origin.as_ref().map(|o| o.held.join(", ")).unwrap_or_default(),
                    "account": c.account.clone().unwrap_or_default(),
                    "pinnable": nm_core::FeedKind::parse(nm_core::decks::split_account(&c.feed_key()).1).is_some_and(|k| k.pinnable()),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    serde_json::to_string(&decks).unwrap_or_else(|_| "[]".into())
}

impl qobject::Decks {
    fn apply(mut self: Pin<&mut Self>, decks: Decks) {
        {
            let mut r = self.as_mut().rust_mut();
            r.decks_json = QString::from(&decks_json(&decks));
            r.active = decks.active as i32;
            r.loaded = true;
            r.state = Some(decks);
        }
        self.changed();
    }

    /// Change the decks and save; the UI updates once saved.
    fn edit(self: Pin<&mut Self>, change: impl FnOnce(&mut Decks) + Send + 'static) {
        let Some(mut decks) = self.state.clone() else { return };
        change(&mut decks);
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            match core.save_decks(decks).await {
                Ok(saved) => {
                    let _ = qt.queue(move |this| this.apply(saved));
                }
                Err(e) => tracing::warn!("couldn't save decks: {e}"),
            }
        });
    }

    pub fn reload(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let decks = core.decks().await;
            let welcome = core.first_run().await;
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().welcome = welcome;
                this.apply(decks)
            });
            if welcome {
                // Follows' notes arrive over the first seconds: suggest from
                // what's here by then.
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                let tags = serde_json::to_string(&core.welcome_hashtags(6).await).unwrap_or_default();
                let still = core.first_run().await;
                let _ = qt.queue(move |mut this| {
                    let mut r = this.as_mut().rust_mut();
                    r.welcome_tags = QString::from(&tags);
                    r.welcome = r.welcome && still;
                    this.changed();
                });
            }
            // Columns kept in sync with their authors.
            if core.sync_imported_columns().await > 0 {
                let decks = core.decks().await;
                let _ = qt.queue(move |this| this.apply(decks));
            }
        });
    }

    pub fn dismiss_welcome(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().welcome = false;
        self.as_mut().changed();
        let Some(core) = app::core() else { return };
        app::spawn(async move { core.mark_welcomed().await });
    }

    pub fn set_active(self: Pin<&mut Self>, index: i32) {
        self.edit(move |d| d.active = index.max(0) as usize);
    }

    pub fn add_deck(self: Pin<&mut Self>, name: &QString) {
        let name = name.to_string().trim().to_string();
        if name.is_empty() {
            return;
        }
        self.edit(move |d| {
            d.decks.push(Deck { id: new_id(), name, icon: String::new(), columns: Vec::new() });
            d.active = d.decks.len() - 1;
        });
    }

    pub fn add_dashboard(self: Pin<&mut Self>, name: &QString, columns_json: &QString) {
        let name = name.to_string().trim().to_string();
        let cols: Vec<serde_json::Value> = serde_json::from_str(&columns_json.to_string()).unwrap_or_default();
        let columns: Vec<Column> = cols
            .iter()
            .filter_map(|c| {
                let s = |k: &str| c.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
                (!s("feed").is_empty()).then(|| Column::builtin(&s("feed"), &s("title"), &s("subtitle")))
            })
            .take(12)
            .collect();
        if name.is_empty() || columns.is_empty() {
            return;
        }
        self.edit(move |d| {
            d.decks.push(Deck { id: new_id(), name, icon: String::new(), columns });
            d.active = d.decks.len() - 1;
        });
    }

    pub fn rename_deck(self: Pin<&mut Self>, index: i32, name: &QString) {
        let name = name.to_string().trim().to_string();
        self.edit(move |d| {
            if let Some(deck) = d.decks.get_mut(index as usize)
                && !name.is_empty()
            {
                deck.name = name;
            }
        });
    }

    pub fn set_deck_icon(self: Pin<&mut Self>, id: &QString, icon: &QString) {
        let (id, icon) = (id.to_string(), icon.to_string());
        if !deck_icons::valid(&icon) {
            return;
        }
        self.edit(move |d| {
            if let Some(deck) = d.decks.iter_mut().find(|d| d.id == id) {
                deck.icon = icon;
            }
        });
    }

    pub fn icons_json(&self, query: &QString) -> QString {
        let icons: Vec<_> = deck_icons::search(&query.to_string())
            .into_iter()
            .map(|i| json!({ "icon": format!("icon:{}", i.name), "label": i.label, "path": i.path }))
            .collect();
        QString::from(&serde_json::Value::Array(icons).to_string())
    }

    pub fn remove_deck(self: Pin<&mut Self>, index: i32) {
        self.edit(move |d| {
            if d.decks.len() > 1 && (index as usize) < d.decks.len() {
                d.decks.remove(index as usize);
                d.active = d.active.min(d.decks.len() - 1);
            }
        });
    }

    pub fn add_builtin(self: Pin<&mut Self>, feed: &QString, title: &QString, subtitle: &QString) {
        let column = Column::builtin(&feed.to_string(), &title.to_string(), &subtitle.to_string());
        self.edit(move |d| {
            let a = d.active;
            d.decks[a].columns.push(column);
        });
    }

    pub fn remove_column(self: Pin<&mut Self>, id: &QString, unshare: bool) {
        let id = id.to_string();
        let shared = self.state.as_ref().and_then(|d| d.column(&id)).and_then(|c| c.shared.clone());
        if unshare && let (Some(d), Some(core)) = (shared, app::core()) {
            app::spawn(async move {
                if let Err(e) = core.unshare_column(&d).await {
                    tracing::warn!("couldn't delete the shared column: {e}");
                }
            });
        }
        self.edit(move |d| {
            for deck in &mut d.decks {
                deck.columns.retain(|c| c.id != id);
            }
        });
    }

    pub fn move_column(self: Pin<&mut Self>, id: &QString, delta: i32) {
        let id = id.to_string();
        self.edit(move |d| {
            for deck in &mut d.decks {
                if let Some(i) = deck.columns.iter().position(|c| c.id == id) {
                    let j = (i as i32 + delta).clamp(0, deck.columns.len() as i32 - 1) as usize;
                    let c = deck.columns.remove(i);
                    deck.columns.insert(j, c);
                }
            }
        });
    }

    pub fn form_diff(&self, before: &QString, after: &QString) -> QString {
        let parse = |q: &QString| serde_json::from_str::<ColumnForm>(&q.to_string()).unwrap_or_default();
        let lines = nm_core::colform::diff(&parse(before), &parse(after));
        QString::from(&serde_json::to_string(&lines).unwrap_or_default())
    }

    pub fn form_for(&self, id: &QString) -> QString {
        let id = id.to_string();
        let spec =
            self.state.as_ref().and_then(|d| d.column(&id)).and_then(Column::as_spec).unwrap_or_else(presets::notes);
        QString::from(&serde_json::to_string(&ColumnForm::from_spec(&spec)).unwrap_or_default())
    }

    pub fn preset_form(&self, preset: &QString) -> QString {
        let mut spec = match preset.to_string().as_str() {
            "beyond" => presets::beyond(),
            "hashtag" => presets::hashtag(""),
            "pow" => presets::proof_of_work(20),
            "conversations" => builtin_spec("conversations").unwrap_or_default(),
            "articles" => builtin_spec("articles").unwrap_or_default(),
            "notifications" => builtin_spec("notifications").unwrap_or_default(),
            _ => presets::notes(),
        };
        if preset.to_string() == "hashtag" {
            spec.title = String::new();
            spec.sources[0].tags.clear();
        }
        let mut form = ColumnForm::from_spec(&spec);
        match preset.to_string().as_str() {
            "people" => {
                form.title = String::new();
                form.description = String::new();
                form.sources[0].who = "people".into();
            }
            "list" => {
                form.title = String::new();
                form.description = String::new();
                form.sources[0].who = "list".into();
            }
            "search" => {
                form.title = String::new();
                form.description = String::new();
                form.sources[0].who = "everyone".into();
                form.replies = "all".into();
                form.min_rank = 5;
            }
            "hashtag" => form.sources[0].who = "everyone".into(),
            _ => {}
        }
        QString::from(&serde_json::to_string(&form).unwrap_or_default())
    }

    pub fn save_form(mut self: Pin<&mut Self>, id: &QString, form_json: &QString) {
        let id = id.to_string();
        let form: ColumnForm = match serde_json::from_str(&form_json.to_string()) {
            Ok(f) => f,
            Err(_) => return self.form_error(QString::from("The form couldn't be read")),
        };
        let existing = self.state.as_ref().and_then(|d| d.column(&id)).cloned();
        let ai = existing.as_ref().and_then(|c| c.spec.as_ref()).and_then(|s| s.ai.clone());
        let spec = match form.to_spec(ai) {
            Ok(s) => s,
            Err(e) => return self.form_error(QString::from(&e)),
        };
        self.as_mut().edit(move |d| {
            match d.column_mut(&id) {
                Some(c) => {
                    c.title = spec.title.clone();
                    c.subtitle = spec.description.clone();
                    c.feed = String::new();
                    c.spec = Some(spec);
                    // Your edit wins over the author's later versions.
                    if let Some(o) = c.origin.as_mut() {
                        o.keep_in_sync = false;
                    }
                }
                None => {
                    let a = d.active;
                    d.decks[a].columns.push(Column::custom(spec));
                }
            }
        });
        self.form_saved();
    }

    pub fn share_column(mut self: Pin<&mut Self>, id: &QString) {
        let id = id.to_string();
        let Some(core) = app::core() else { return };
        self.as_mut().rust_mut().busy = true;
        self.as_mut().busy_changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.share_column(&id).await;
            let decks = core.decks().await;
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().busy = false;
                this.as_mut().busy_changed();
                this.as_mut().apply(decks);
                match result {
                    Ok(naddr) => this.shared(true, QString::from(&naddr)),
                    Err(e) => this.shared(false, QString::from(&e.to_string())),
                }
            });
        });
    }

    pub fn preview_import(mut self: Pin<&mut Self>, link: &QString) {
        let link = link.to_string();
        let Some(core) = app::core() else { return };
        {
            let mut r = self.as_mut().rust_mut();
            r.busy = true;
            r.imported = None;
            r.import_json = QString::default();
        }
        self.as_mut().busy_changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.import_column(&link).await;
            let author = match &result {
                Ok(i) => match nm_core::nostr_sdk::prelude::PublicKey::from_hex(&i.origin.author) {
                    Ok(pk) => core
                        .profiles(&[pk])
                        .await
                        .first()
                        .and_then(nm_core::display_name)
                        .unwrap_or_else(|| format!("{}…", &i.origin.author[..8])),
                    Err(_) => String::new(),
                },
                Err(_) => String::new(),
            };
            let _ = qt.queue(move |mut this| {
                let preview = match &result {
                    Ok(i) => json!({
                        "ok": true,
                        "title": i.spec.title,
                        "description": i.spec.description,
                        "author": author,
                        "sources": i.spec.sources.iter().map(nm_core::colform::summarize).collect::<Vec<_>>(),
                        "relays": i.relays,
                        "filters": ColumnForm::from_spec(&i.spec),
                    }),
                    Err(e) => json!({ "ok": false, "error": e.to_string() }),
                };
                {
                    let mut r = this.as_mut().rust_mut();
                    r.busy = false;
                    r.import_json = QString::from(&preview.to_string());
                    r.imported = result.ok();
                }
                this.busy_changed();
            });
        });
    }

    pub fn compile(mut self: Pin<&mut Self>, request: &QString, current_json: &QString) {
        let Some(core) = app::core() else { return };
        let request = request.to_string();
        let current: Option<ColumnForm> = serde_json::from_str(&current_json.to_string()).ok();
        self.as_mut().rust_mut().thinking = true;
        self.as_mut().busy_changed();
        let qt = self.qt_thread();
        app::spawn(async move {
            let result = core.compile_column(&request, current).await;
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().thinking = false;
                this.as_mut().busy_changed();
                match result {
                    Ok(c) => {
                        let form = serde_json::to_string(&c.form).unwrap_or_default();
                        this.compiled(QString::from(&form), QString::from(&c.explanation));
                    }
                    Err(e) => this.form_error(QString::from(&e.to_string())),
                }
            });
        });
    }

    pub fn load_shared(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let listed = core.shared_columns(None).await;
            let json = serde_json::to_string(&listed).unwrap_or_default();
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().shared_json = QString::from(&json);
                this.busy_changed();
            });
        });
    }

    pub fn load_dvms(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let json = serde_json::to_string(&core.discovery_dvms(30).await).unwrap_or_default();
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().dvms_json = QString::from(&json);
                this.busy_changed();
            });
        });
    }

    pub fn load_rankings(self: Pin<&mut Self>) {
        self.pick_ranking(&QString::default());
    }

    pub fn pick_ranking(self: Pin<&mut Self>, id: &QString) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        let id = id.to_string();
        app::spawn(async move {
            let json = nm_view::published::pick(&core, &id).await.to_string();
            let _ = qt.queue(move |mut this| {
                this.as_mut().rust_mut().rankings_json = QString::from(&json);
                this.busy_changed();
            });
        });
    }

    pub fn add_imported(self: Pin<&mut Self>, keep_in_sync: bool) {
        let Some(imported) = self.imported.clone() else { return };
        self.edit(move |d| {
            let mut c = Column::custom(imported.spec);
            let mut origin = imported.origin;
            origin.keep_in_sync = keep_in_sync;
            c.origin = Some(origin);
            let a = d.active;
            d.decks[a].columns.push(c);
        });
    }

    pub fn set_column_account(self: Pin<&mut Self>, id: &QString, pubkey_hex: &QString) {
        let id = id.to_string();
        let pk = pubkey_hex.to_string();
        let account = nm_core::nostr_sdk::prelude::PublicKey::from_hex(&pk).ok().map(|p| p.to_hex());
        self.edit(move |d| {
            if let Some(c) = d.column_mut(&id) {
                c.account = account;
            }
        });
    }

    pub fn accept_column_update(self: Pin<&mut Self>, id: &QString) {
        let id = id.to_string();
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            if core.accept_column_update(&id).await {
                let decks = core.decks().await;
                let _ = qt.queue(move |this| this.apply(decks));
            }
        });
    }

    pub fn set_keep_in_sync(self: Pin<&mut Self>, id: &QString, on: bool) {
        let id = id.to_string();
        self.edit(move |d| {
            if let Some(o) = d.column_mut(&id).and_then(|c| c.origin.as_mut()) {
                o.keep_in_sync = on;
            }
        });
    }
}

impl qobject::Decks {
    pub fn refresh_assistant(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        app::spawn(async move {
            let prefs = core.prefs().await;
            let name = nm_core::ai::Backend::choose(&prefs.ai_backend, &prefs.ai_model).map(|b| b.name()).unwrap_or("");
            let _ = qt.queue(move |mut this| {
                if this.assistant.to_string() != name {
                    this.as_mut().rust_mut().assistant = QString::from(name);
                    this.busy_changed();
                }
            });
        });
    }
}

impl cxx_qt::Initialize for qobject::Decks {
    /// Decks that arrive from another device replace the shown ones.
    fn initialize(self: Pin<&mut Self>) {
        let Some(core) = app::core() else { return };
        let qt = self.qt_thread();
        self.refresh_assistant();
        app::spawn(async move {
            let mut events = core.subscribe();
            loop {
                match events.recv().await {
                    Ok(nm_core::CoreEvent::Synced) | Ok(nm_core::CoreEvent::DecksChanged) => {
                        let decks = core.decks().await;
                        if qt
                            .queue(move |mut this| {
                                this.as_mut().refresh_assistant();
                                this.apply(decks)
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    _ => {}
                }
            }
        });
    }
}
