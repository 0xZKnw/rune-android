//! Woodcut-styled mobile interface: local LFM3 chat on the phone and the paired PC agent
//! companion, plus settings. Follows Trellis Desktop 3's Estampe tokens, book headings and warm
//! print.

use rune::{Color, Cx, El, ScrollSpec, Span, TextStyle, Tx, col, el, row, text, text_input};

use crate::app::{ChatMsg, State, Tab};
use crate::prefs::{PerformanceSettings, ThemePref};
use crate::remote::{RemoteMessage, SessionSummary};
use crate::theme::{Palette, book, mono, palette, style};

fn dot(color: Color, size: f32) -> El {
    el().size(size, size).radius(size / 2.0).fill(color)
}

fn section_title(title: &str, p: &Palette) -> El {
    text(title.to_string())
        .font(mono(10.5, 600.0).tracking(1.0))
        .color(p.quiet)
        .px(2.0)
}

fn card(p: &Palette) -> El {
    col()
        .w_full()
        .padding(14.0)
        .gap(10.0)
        .fill(p.panel())
        .radius(14.0)
        .border(0.5, p.edge())
}

fn brand(p: &Palette, small: bool) -> El {
    row()
        .gap(8.0)
        .center_y()
        .child(
            text("Rune")
                .font(book(if small { 22.0 } else { 28.0 }))
                .color(p.ink),
        )
        .child(el().size(7.0, 7.0).radius(3.5).fill(p.live))
}

fn action_button(key: &str, label: &str, primary: bool, enabled: bool, p: &Palette) -> El {
    let mut b = row()
        .key(key.to_string())
        .role("button")
        .focusable(true)
        .label(label.to_string())
        .h(42.0)
        .px(16.0)
        .gap(6.0)
        .center_y()
        .radius(12.0)
        .fill(if primary { p.ink } else { p.c(0.06) })
        .hover_fill(if primary { p.signal } else { p.c(0.10) })
        .press_fill(if primary { p.contrast } else { p.c(0.14) })
        .child(
            text(label.to_string())
                .font(style(14.0, if primary { 600.0 } else { 500.0 }))
                .color(if primary { p.on_accent } else { p.ink }),
        );
    if !enabled {
        b = b.disabled(true).opacity(0.42);
    }
    b
}

fn field(edit: &rune::TextEdit, text_style: TextStyle, placeholder: &str, p: &Palette) -> El {
    text_input(edit, text_style)
        .placeholder(placeholder, p.quiet)
        .color(p.ink)
        .w_full()
        .min_h(46.0)
        .px(14.0)
        .pt(12.0)
        .pb(12.0)
        .fill(p.composer)
        .radius(12.0)
        .border(1.0, p.edge())
}

fn error_banner(message: &str, key: &str, p: &Palette, on_close: fn(&mut State)) -> El {
    row()
        .key(key.to_string())
        .w_full()
        .gap(10.0)
        .center_y()
        .padding(12.0)
        .fill(p.failure().alpha(0.13))
        .radius(12.0)
        .border(0.5, p.failure().alpha(0.35))
        .child(
            text(message.to_string())
                .font(style(12.5, 400.0))
                .color(if p.dark {
                    Color::WHITE.alpha(0.88)
                } else {
                    p.failure()
                })
                .grow(1.0)
                .wrap(),
        )
        .child(
            row()
                .key(format!("{key}-close"))
                .role("button")
                .focusable(true)
                .label("Fermer")
                .px(8.0)
                .h(28.0)
                .center_y()
                .radius(8.0)
                .hover_fill(p.c(0.08))
                .child(text("Fermer").font(style(12.0, 500.0)).color(p.ink))
                .on_press(move |s: &mut State| on_close(s)),
        )
}

fn chip(label: &str, active: bool, p: &Palette) -> El {
    text(label.to_string())
        .font(mono(10.5, 500.0))
        .color(if active { p.ink } else { p.quiet })
        .px(9.0)
        .py(4.0)
        .radius(8.0)
        .fill(if active { p.c(0.10) } else { p.c(0.04) })
}

fn notice_pill(note: &str, p: &Palette) -> El {
    text(note.to_string())
        .font(mono(11.0, 500.0))
        .color(p.ink)
        .px(12.0)
        .py(6.0)
        .radius(10.0)
        .fill(p.c(0.09))
        .border(0.5, p.edge())
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let dark = match s.prefs.theme {
        ThemePref::System => cx.system_dark(),
        ThemePref::Dark => true,
        ThemePref::Light => false,
    };
    let p = palette(dark);
    let [top, right, bottom, left] = cx.safe_area();
    let keyboard = cx.keyboard_inset();
    let show_tabs = keyboard < 1.0;
    let body = match s.tab {
        Tab::Local => local_page(s, &p),
        Tab::Remote => remote_page(s, &p),
        Tab::Settings => settings_page(s, &p),
    };
    let mut root = col()
        .key("rune-app")
        .w_full()
        .h_full()
        .fill(p.canvas)
        .pt(top)
        .pl(left)
        .pr(right);
    root = if show_tabs {
        root.pb(0.0)
    } else {
        root.pb(keyboard)
    };
    root = root.child(body);
    if let Some((note, _)) = &s.notice {
        root = root.child(
            row()
                .w_full()
                .justify_center()
                .pb(6.0)
                .child(notice_pill(note, &p)),
        );
    }
    if show_tabs {
        root = root.child(tab_bar(s, &p, bottom));
    }
    root
}

fn tab_bar(s: &State, p: &Palette, bottom: f32) -> El {
    let tabs = [
        ("tab-local", "Local", Tab::Local),
        ("tab-agent", "Agent", Tab::Remote),
        ("tab-settings", "Réglages", Tab::Settings),
    ];
    let mut bar = col()
        .key("tab-bar")
        .role("tablist")
        .label("Navigation")
        .w_full()
        .h(58.0 + bottom)
        .pb(bottom)
        .fill(p.sidebar)
        .child(el().w_full().h(0.5).fill(p.edge()));
    let mut content = row().w_full().grow(1.0).fill(p.sidebar);
    for (key, label, tab) in tabs {
        let active = s.tab == tab;
        let mut b = col()
            .key(key.to_string())
            .role("tab")
            .focusable(true)
            .label(label.to_string())
            .grow(1.0)
            .h_full()
            .center()
            .gap(4.0)
            .child(dot(if active { p.live } else { Color::TRANSPARENT }, 5.0))
            .child(
                text(label.to_string())
                    .font(style(12.5, if active { 600.0 } else { 450.0 }))
                    .color(if active { p.ink } else { p.quiet }),
            )
            .on_press(move |s: &mut State| {
                s.tab = tab;
            });
        if active {
            b = b.fill(p.c(0.045));
        }
        content = content.child(b);
    }
    bar = bar.child(content);
    bar
}

// MARK: Local LFM3 page

fn local_page(s: &State, p: &Palette) -> El {
    if s.local.messages.is_empty() {
        local_home(s, p)
    } else {
        local_chat(s, p)
    }
}

fn local_header(s: &State, p: &Palette, show_new: bool) -> El {
    let mut r = row()
        .w_full()
        .h(54.0)
        .px(16.0)
        .gap(10.0)
        .center_y()
        .child(brand(p, true));
    r = r.child(
        row()
            .gap(6.0)
            .center_y()
            .px(10.0)
            .h(28.0)
            .radius(14.0)
            .fill(p.composer)
            .border(0.5, p.edge())
            .child(dot(engine_dot_color(s, p), 6.0))
            .child(text("LFM3 1.7B").font(style(11.5, 500.0)).color(p.ink)),
    );
    r = r.child(el().grow(1.0));
    if show_new {
        r = r.child(
            row()
                .key("local-new-chat")
                .role("button")
                .focusable(true)
                .label("Nouvelle conversation")
                .h(32.0)
                .px(10.0)
                .center_y()
                .radius(9.0)
                .fill(p.c(0.05))
                .hover_fill(p.c(0.09))
                .child(text("Nouveau").font(style(12.0, 500.0)).color(p.ink))
                .on_press(|s: &mut State| s.new_local_chat()),
        );
    }
    r
}

fn engine_dot_color(s: &State, p: &Palette) -> Color {
    if s.local.error.is_some() {
        p.failure()
    } else if s.local.busy {
        if s.local.ready { p.live } else { p.warning() }
    } else if s.local.ready {
        p.success()
    } else {
        p.quiet
    }
}

fn saved_model_status(s: &State) -> bool {
    s.prefs
        .local_model
        .as_ref()
        .is_some_and(|path| std::path::Path::new(path).is_dir())
}

fn local_home(s: &State, p: &Palette) -> El {
    let image = if p.dark {
        &s.landscape_dark
    } else {
        &s.landscape_light
    };
    let saved = saved_model_status(s);
    let mut overlay = col()
        .key("local-home-overlay")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .pt(8.0)
        .pb(10.0);
    overlay = overlay.child(local_header(s, p, false));
    // Hero copy sits a little below the middle, over the lake, as the desktop print does.
    let mut hero = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(24.0)
        .gap(12.0)
        .justify_center()
        .items_center();
    let heading = "Sur quoi travaille-t-on ?";
    let italic = "travaille-t-on";
    let spans: Vec<Span> = heading
        .find(italic)
        .map(|pos| Span::new(pos, pos + italic.len()).italic())
        .into_iter()
        .collect();
    hero = hero
        .child(
            text(heading)
                .key("local-greeting")
                .role("heading")
                .font(book(33.0).tracking(0.4))
                .spans(spans)
                .color(p.ink)
                .wrap(),
        )
        .child(
            text(if s.local.ready {
                "LFM3 1.7B · EXL3 · 100 % local"
            } else {
                "Votre IA, sur votre téléphone · 100 % local"
            })
            .font(mono(10.5, 400.0))
            .color(p.secondary),
        );
    if !s.local.ready && !s.local.busy {
        hero = hero.child(
            action_button(
                "local-primary",
                if saved {
                    "Charger LFM3"
                } else {
                    "Importer mon modèle"
                },
                true,
                true,
                p,
            )
            .on_press(|s: &mut State, tx: &mut Tx| {
                if saved_model_status(s) {
                    s.load_saved_local()
                } else {
                    s.import_local(tx)
                }
            }),
        );
        if saved {
            hero = hero.child(
                row()
                    .key("local-import-other")
                    .role("button")
                    .focusable(true)
                    .label("Importer un autre modèle")
                    .px(10.0)
                    .h(30.0)
                    .center_y()
                    .child(
                        text("Importer un autre modèle")
                            .font(style(12.0, 500.0))
                            .color(p.secondary),
                    )
                    .on_press(|s: &mut State, tx: &mut Tx| {
                        s.local.busy = false;
                        s.import_local(tx)
                    }),
            );
        }
        hero = hero.child(
            text("Sélectionnez config.json, tokenizer.json et les .safetensors ensemble")
                .font(mono(9.5, 400.0))
                .color(p.quiet)
                .wrap(),
        );
    } else if s.local.busy {
        hero = hero.child(
            row().gap(8.0).center_y().child(dot(p.live, 7.0)).child(
                text(s.local.status.clone())
                    .font(mono(11.0, 400.0))
                    .color(p.secondary),
            ),
        );
    }
    overlay = overlay.child(hero);
    if let Some(error) = &s.local.error {
        overlay = overlay.child(row().w_full().px(14.0).pb(8.0).child(error_banner(
            error,
            "local-error",
            p,
            |s| s.dismiss_local_error(),
        )));
    }
    overlay = overlay.child(row().w_full().px(14.0).child(local_composer(s, p, true)));
    col()
        .key("local-home")
        .w_full()
        .h_full()
        .fill(p.canvas)
        .child(
            el().absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .pixels(image)
                .opacity(if p.dark { 0.94 } else { 0.86 }),
        )
        .child(overlay)
}

fn local_chat(s: &State, p: &Palette) -> El {
    let mut list = col()
        .key("local-messages")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: true });
    let mut inner = col().w_full().px(16.0).pt(12.0).pb(18.0).gap(22.0);
    for (i, message) in s.local.messages.iter().enumerate() {
        inner = inner.child(local_message(i, message, p));
    }
    list = list.child(inner);
    let mut page = col()
        .key("local-page")
        .w_full()
        .h_full()
        .child(local_header(s, p, true))
        .child(list);
    if let Some(error) = &s.local.error {
        page = page.child(row().w_full().px(14.0).pb(6.0).child(error_banner(
            error,
            "local-error",
            p,
            |s| s.dismiss_local_error(),
        )));
    }
    page = page.child(
        row()
            .w_full()
            .px(14.0)
            .pb(8.0)
            .child(local_composer(s, p, false)),
    );
    page
}

fn local_message(index: usize, message: &ChatMsg, p: &Palette) -> El {
    if message.role == "user" {
        row().w_full().justify_end().child(
            el().key(format!("local-user-{index}"))
                .max_w(320.0)
                .padding(12.0)
                .fill(p.c(0.055))
                .radius(15.0)
                .border(0.5, p.edge())
                .child(
                    text(message.text.clone())
                        .font(style(15.5, 400.0).lh(23.0))
                        .color(p.ink)
                        .selectable(true)
                        .wrap(),
                ),
        )
    } else {
        let mut c = col()
            .key(format!("local-assistant-{index}"))
            .w_full()
            .gap(8.0)
            .child(
                text(if message.text.is_empty() {
                    "…"
                } else {
                    message.text.as_str()
                })
                .font(style(16.0, 400.0).lh(25.0))
                .color(p.ink)
                .selectable(true)
                .wrap(),
            );
        if let Some(speed) = &message.speed {
            c = c.child(text(speed.clone()).font(mono(10.5, 400.0)).color(p.quiet));
        }
        c
    }
}

fn local_composer(s: &State, p: &Palette, home: bool) -> El {
    let can_send = s.local.ready && !s.local.busy && !s.local.draft.text.trim().is_empty();
    let mut input = field(
        &s.local.draft,
        book(16.0).lh(24.0),
        if home {
            "Décris ta tâche…"
        } else {
            "Écrivez un message…"
        },
        p,
    )
    .key("local-composer")
    .label("Message LFM3")
    .min_h(if home { 58.0 } else { 46.0 })
    .pt(12.0)
    .pb(8.0)
    .fill(Color::TRANSPARENT)
    .border(0.0, Color::TRANSPARENT);
    if !s.local.ready || s.local.busy {
        input = input.disabled(true).opacity(0.78);
    }
    input = input
        .on_edit(|s: &mut State| &mut s.local.draft)
        .on_submit(|s: &mut State, _tx: &mut Tx| s.send_local());
    let button_label = if s.local.busy {
        "Arrêter la génération"
    } else if !s.local.ready {
        "Charger ou importer un modèle"
    } else {
        "Envoyer"
    };
    let (symbol, active) = if s.local.busy {
        ("■", true)
    } else {
        ("↑", can_send)
    };
    let send = el()
        .key("local-send")
        .role("button")
        .focusable(true)
        .label(button_label)
        .size(38.0, 38.0)
        .radius(if home { 10.0 } else { 19.0 })
        .center()
        .fill(if active { p.ink } else { p.ink.alpha(0.16) })
        .shadow(2.0, 4.0, Color::BLACK.alpha(0.18))
        .child(text(symbol).font(style(17.0, 600.0)).color(if active {
            p.on_accent
        } else {
            p.ink.alpha(0.38)
        }))
        .on_press(|s: &mut State, _tx: &mut Tx| {
            if s.local.busy {
                s.stop_local();
            } else {
                s.send_local();
            }
        });
    let send = if active || s.local.busy {
        send
    } else {
        send.disabled(true)
    };
    let mut card = col()
        .w_full()
        .padding(10.0)
        .gap(4.0)
        .fill(p.composer)
        .radius(18.0)
        .border(1.0, p.edge())
        .shadow(6.0, 18.0, Color::BLACK.alpha(0.22))
        .child(input)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .pl(4.0)
                .child(dot(engine_dot_color(s, p), 6.0))
                .child(
                    text(if s.local.busy {
                        s.local.status.clone()
                    } else if s.local.ready {
                        "LFM3 1.7B · Local".into()
                    } else {
                        s.local.status.clone()
                    })
                    .font(style(11.5, 400.0))
                    .color(p.quiet)
                    .truncate()
                    .grow(1.0),
                )
                .child(send),
        );
    if s.local.diagnostics.is_some() && !s.local.busy {
        card = card.child(
            row()
                .key("local-copy-diagnostics")
                .role("button")
                .focusable(true)
                .label("Copier le diagnostic")
                .px(4.0)
                .h(22.0)
                .center_y()
                .child(
                    text("Copier le diagnostic")
                        .font(mono(10.0, 500.0))
                        .color(p.secondary),
                )
                .on_press(|s: &mut State, tx: &mut Tx| s.copy_diagnostics(tx)),
        );
    }
    card
}

// MARK: Remote PC companion

fn remote_page(s: &State, p: &Palette) -> El {
    if s.remote.open_id.is_some() {
        remote_session(s, p)
    } else if s.remote.connected || s.remote.reconnecting {
        remote_home(s, p)
    } else {
        remote_connect(s, p)
    }
}

fn remote_connect(s: &State, p: &Palette) -> El {
    let saved_token = s.remote.saved_token.is_some();
    let code_empty = s.remote.code.text.trim().is_empty();
    let can_connect = !s.remote.connecting
        && !s.remote.url.text.trim().is_empty()
        && (!code_empty || (saved_token && s.remote.saved_url.is_some()));
    let mut url = field(
        &s.remote.url,
        mono(13.5, 400.0),
        "http://192.168.1.20:47831",
        p,
    )
    .key("remote-url")
    .label("Adresse du PC")
    .single_line()
    .on_edit(|s: &mut State| &mut s.remote.url);
    let mut code = field(&s.remote.code, mono(16.0, 500.0), "123456", p)
        .key("remote-code")
        .label("Code d’appairage")
        .single_line()
        .on_edit(|s: &mut State| &mut s.remote.code)
        .on_submit(|s: &mut State, _tx: &mut Tx| s.connect_remote());
    if s.remote.connecting {
        url = url.disabled(true).opacity(0.6);
        code = code.disabled(true).opacity(0.6);
    }
    let mut c = col().w_full().pt(8.0).pb(24.0);
    c = c.child(remote_header(s, p, false, false));
    let scroll = col()
        .key("remote-connect")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    let mut body = col()
        .w_full()
        .px(18.0)
        .pt(14.0)
        .pb(28.0)
        .gap(18.0)
        .items_center();
    body = body
        .child(
            text("Connectez votre ordinateur")
                .font(book(30.0))
                .color(p.ink)
                .role("heading")
                .wrap(),
        )
        .child(
            text("Sur votre Mac, ouvrez Rune Desktop → Server → Téléphone. Saisissez l’adresse et le code d’appairage pour piloter les tâches de l’agent depuis ce téléphone.")
                .font(style(13.5, 400.0).lh(20.0))
                .color(p.secondary)
                .wrap(),
        )
        .child(
            card(p)
                .gap(12.0)
                .child(
                    col()
                        .w_full()
                        .gap(6.0)
                        .child(text("Adresse du PC").font(style(11.5, 500.0)).color(p.secondary))
                        .child(url),
                )
                .child(
                    col()
                        .w_full()
                        .gap(6.0)
                        .child(text("Code d’appairage").font(style(11.5, 500.0)).color(p.secondary))
                        .child(code),
                )
                .child(
                    text(if code_empty && saved_token && s.remote.saved_url.is_some() {
                        "Ce PC est déjà associé : laissez le code vide pour vous reconnecter."
                    } else {
                        "Le code à 6 chiffres est affiché dans Server → Téléphone."
                    })
                    .font(mono(10.0, 400.0))
                    .color(p.quiet)
                    .wrap(),
                ),
        );
    if let Some(error) = &s.remote.error {
        body = body.child(error_banner(error, "remote-error", p, |s| {
            s.dismiss_remote_error()
        }));
    }
    if s.remote.connecting {
        body = body.child(
            row().gap(8.0).center_y().child(dot(p.live, 7.0)).child(
                text("Connexion au PC…")
                    .font(mono(11.0, 400.0))
                    .color(p.secondary),
            ),
        );
    }
    body = body.child(
        action_button(
            "remote-connect-button",
            if s.remote.connecting {
                "Connexion…"
            } else if code_empty && s.remote.saved_url.is_some() {
                "Se reconnecter"
            } else {
                "Se connecter"
            },
            true,
            can_connect,
            p,
        )
        .on_press(|s: &mut State| s.connect_remote()),
    );
    if saved_token {
        body = body.child(
            row()
                .key("remote-forget")
                .role("button")
                .focusable(true)
                .label("Oublier ce PC")
                .px(10.0)
                .h(30.0)
                .center_y()
                .child(
                    text("Oublier ce PC")
                        .font(style(12.0, 500.0))
                        .color(p.secondary),
                )
                .on_press(|s: &mut State| s.disconnect_remote()),
        );
    }
    c = c.child(scroll.child(body));
    c
}

fn remote_header(_s: &State, p: &Palette, show_back: bool, show_refresh: bool) -> El {
    let mut r = row().w_full().h(54.0).px(14.0).gap(10.0).center_y();
    if show_back {
        r = r.child(
            row()
                .key("remote-back")
                .role("button")
                .focusable(true)
                .label("Retour aux tâches")
                .h(34.0)
                .px(8.0)
                .center_y()
                .radius(9.0)
                .hover_fill(p.c(0.08))
                .child(text("‹ Tâches").font(style(13.0, 500.0)).color(p.ink))
                .on_press(|s: &mut State| s.close_remote_session()),
        );
    } else {
        r = r.child(brand(p, true));
    }
    r = r.child(el().grow(1.0));
    if show_refresh {
        r = r.child(
            row()
                .key("remote-refresh")
                .role("button")
                .focusable(true)
                .label("Actualiser")
                .h(32.0)
                .px(10.0)
                .center_y()
                .radius(9.0)
                .fill(p.c(0.05))
                .hover_fill(p.c(0.09))
                .child(text("↻").font(style(16.0, 500.0)).color(p.ink))
                .on_press(|s: &mut State| s.refresh_remote()),
        );
    }
    r
}

fn status_color(s: &State, p: &Palette) -> Color {
    if s.remote.reconnecting || !s.remote.connected && s.remote.error.is_some() {
        p.failure()
    } else if s.remote.info.busy || s.remote.info.tuning {
        p.live
    } else if s.remote.info.engine_state == "ready" {
        p.success()
    } else if s.remote.info.engine_state == "idle" {
        p.warning()
    } else {
        p.quiet
    }
}

fn remote_home(s: &State, p: &Palette) -> El {
    let info = &s.remote.info;
    let engine_text = if info.busy || info.tuning {
        "Agent en cours sur le PC"
    } else {
        match info.engine_state.as_str() {
            "ready" => "Modèle prêt sur le PC",
            "loading" => "Chargement du modèle sur le PC",
            "failed" => "Le moteur du PC a échoué",
            "idle" => "Aucun modèle chargé sur le PC",
            _ => "Connexion au PC",
        }
    };
    let model = info
        .model_label
        .clone()
        .or_else(|| info.model.clone())
        .unwrap_or_else(|| "Aucun modèle".into());
    let mut page = col().key("remote-home").w_full().h_full();
    page = page.child(remote_header(s, p, false, true));
    let mut body = col().w_full().px(16.0).pt(6.0).pb(12.0).gap(14.0);
    // PC status card.
    body = body.child(
        card(p)
            .padding(12.0)
            .gap(8.0)
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(dot(status_color(s, p), 8.0))
                    .child(
                        text(format!("{} · {}", info.name, engine_text))
                            .font(style(12.5, 500.0))
                            .color(p.ink)
                            .grow(1.0)
                            .truncate(),
                    )
                    .child(chip(
                        &format!(
                            "v{}",
                            if info.version.is_empty() {
                                "?"
                            } else {
                                &info.version
                            }
                        ),
                        false,
                        p,
                    )),
            )
            .child(
                text(model)
                    .font(mono(10.5, 400.0))
                    .color(p.secondary)
                    .truncate(),
            ),
    );
    if s.remote.reconnecting || !s.remote.connected {
        body = body.child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    text("Connexion perdue — nouvelle tentative…")
                        .font(mono(10.5, 400.0))
                        .color(p.warning())
                        .grow(1.0),
                )
                .child(
                    row()
                        .key("remote-reconnect")
                        .role("button")
                        .focusable(true)
                        .label("Reconnecter")
                        .h(30.0)
                        .px(10.0)
                        .center_y()
                        .radius(8.0)
                        .fill(p.c(0.07))
                        .child(text("Reconnecter").font(style(12.0, 500.0)).color(p.ink))
                        .on_press(|s: &mut State| s.reconnect_remote()),
                ),
        );
    }
    // New task composer.
    let can_create =
        s.remote.connected && !info.busy && !info.tuning && !s.remote.prompt.text.trim().is_empty();
    let mut prompt = field(
        &s.remote.prompt,
        style(15.0, 400.0).lh(22.0),
        "Décrivez la tâche à lancer sur le PC…",
        p,
    )
    .key("remote-prompt")
    .label("Nouvelle tâche")
    .min_h(72.0)
    .on_edit(|s: &mut State| &mut s.remote.prompt)
    .on_submit(|s: &mut State, _tx: &mut Tx| s.create_remote());
    if !s.remote.connected || info.busy {
        prompt = prompt.disabled(true).opacity(0.65);
    }
    let folder_label = s
        .remote
        .folder
        .as_deref()
        .map(short_folder)
        .unwrap_or_else(|| "Copie privée".into());
    let project_label = s
        .remote
        .project_id
        .as_ref()
        .and_then(|id| info.projects.iter().find(|p| &p.id == id))
        .map(|p| p.name.clone())
        .unwrap_or_else(|| "Sans projet".into());
    let mut composer = col()
        .w_full()
        .padding(10.0)
        .gap(8.0)
        .fill(p.composer)
        .radius(16.0)
        .border(1.0, p.edge())
        .child(prompt)
        .child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(
                    mode_pill("Agent", !s.remote.mode_plan, p).on_press(|s: &mut State| {
                        s.remote.mode_plan = false;
                    }),
                )
                .child(
                    mode_pill("Plan", s.remote.mode_plan, p).on_press(|s: &mut State| {
                        s.remote.mode_plan = true;
                    }),
                )
                .child(
                    chip(&folder_label, s.remote.folder.is_some(), p)
                        .key("remote-folder")
                        .role("button")
                        .label("Dossier de travail")
                        .on_press(|s: &mut State| cycle_folder(s)),
                )
                .child(el().grow(1.0))
                .child(
                    el().key("remote-create")
                        .role("button")
                        .focusable(true)
                        .label("Lancer la tâche")
                        .size(36.0, 36.0)
                        .radius(18.0)
                        .center()
                        .fill(if can_create { p.ink } else { p.ink.alpha(0.16) })
                        .child(text("↑").font(style(16.0, 600.0)).color(if can_create {
                            p.on_accent
                        } else {
                            p.ink.alpha(0.38)
                        }))
                        .on_press(|s: &mut State| s.create_remote()),
                ),
        );
    if !info.projects.is_empty() {
        composer = composer.child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(
                    chip(&project_label, s.remote.project_id.is_some(), p)
                        .key("remote-project")
                        .role("button")
                        .label("Projet")
                        .on_press(|s: &mut State| cycle_project(s)),
                )
                .child(
                    text(if info.busy {
                        "Une tâche tourne déjà sur le PC"
                    } else {
                        "Plan : propose sans outils"
                    })
                    .font(mono(9.5, 400.0))
                    .color(p.quiet)
                    .truncate()
                    .grow(1.0),
                ),
        );
    }
    body = body.child(composer);
    if let Some(error) = &s.remote.error {
        body = body.child(error_banner(error, "remote-error", p, |s| {
            s.dismiss_remote_error()
        }));
    }
    body = body.child(
        row()
            .w_full()
            .px(2.0)
            .center_y()
            .child(section_title("TÂCHES", p).grow(1.0))
            .child(
                text(format!("{}", info.sessions.len()))
                    .font(mono(10.0, 500.0))
                    .color(p.quiet),
            ),
    );
    let mut list = col()
        .key("remote-sessions")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    let mut inner = col().w_full().gap(8.0).pb(14.0);
    if info.sessions.is_empty() {
        inner = inner.child(
            card(p)
                .child(text("Aucune tâche sur le PC").font(style(13.5, 500.0)).color(p.ink))
                .child(
                    text("Lancez une tâche ci-dessus : elle apparaîtra ici avec la réponse et les outils utilisés par l’agent.")
                        .font(style(12.0, 400.0).lh(18.0))
                        .color(p.secondary)
                        .wrap(),
                ),
        );
    } else {
        for session in &info.sessions {
            inner = inner.child(session_row(session, p));
        }
    }
    list = list.child(inner);
    page = page.child(col().w_full().grow(1.0).min_h(0.0).child(body).child(list));
    page
}

fn mode_pill(label: &str, selected: bool, p: &Palette) -> El {
    row()
        .key(format!("mode-{label}"))
        .role("button")
        .focusable(true)
        .label(label.to_string())
        .h(28.0)
        .px(9.0)
        .center_y()
        .radius(8.0)
        .fill(if selected { p.c(0.10) } else { p.c(0.035) })
        .hover_fill(p.c(0.09))
        .child(
            text(label.to_string())
                .font(style(11.5, if selected { 600.0 } else { 450.0 }))
                .color(if selected { p.ink } else { p.quiet }),
        )
}

fn short_folder(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| path.to_string())
}

fn cycle_folder(s: &mut State) {
    let mut options: Vec<Option<String>> = vec![None];
    options.extend(s.remote.info.folders.iter().cloned().map(Some));
    let pos = options
        .iter()
        .position(|f| f == &s.remote.folder)
        .unwrap_or(0);
    s.remote.folder = options[(pos + 1) % options.len()].clone();
}

fn cycle_project(s: &mut State) {
    let mut options: Vec<Option<String>> = vec![None];
    options.extend(s.remote.info.projects.iter().map(|p| Some(p.id.clone())));
    let pos = options
        .iter()
        .position(|p| p == &s.remote.project_id)
        .unwrap_or(0);
    s.remote.project_id = options[(pos + 1) % options.len()].clone();
}

fn short_time(iso: &str) -> String {
    let t = iso.trim_end_matches('Z').replace('T', " ");
    t.chars().take(16).collect()
}

fn session_row(session: &SessionSummary, p: &Palette) -> El {
    let id = session.id.clone();
    let mut meta = row().w_full().gap(6.0).center_y();
    if session.busy {
        meta = meta
            .child(dot(p.live, 6.0))
            .child(text("En cours").font(mono(9.5, 500.0)).color(p.live));
    } else if session.error.is_some() {
        meta = meta.child(text("Échec").font(mono(9.5, 500.0)).color(p.failure()));
    }
    let origin = session
        .project_name
        .clone()
        .or_else(|| session.folder.as_deref().map(short_folder));
    if let Some(origin) = origin {
        meta = meta.child(
            text(origin)
                .font(mono(9.5, 400.0))
                .color(p.quiet)
                .truncate(),
        );
    }
    if session.pinned {
        meta = meta.child(text("Épinglée").font(mono(9.5, 400.0)).color(p.quiet));
    }
    meta = meta.child(el().grow(1.0)).child(
        text(short_time(&session.updated_at))
            .font(mono(9.5, 400.0))
            .color(p.quiet),
    );
    col()
        .key(format!("session-{}", session.id))
        .role("button")
        .focusable(true)
        .label(format!("Tâche {}", session.title))
        .w_full()
        .padding(15.0)
        .gap(6.0)
        .fill(p.panel())
        .radius(14.0)
        .border(0.5, p.edge())
        .hover_fill(p.c(0.06))
        .press_fill(p.c(0.09))
        .child(
            text(session.title.clone())
                .font(style(15.0, 550.0))
                .color(p.ink)
                .truncate(),
        )
        .child(
            text(if session.preview.is_empty() {
                "…"
            } else {
                session.preview.as_str()
            })
            .font(style(12.5, 400.0).lh(18.0))
            .color(p.secondary)
            .max_lines(2)
            .wrap(),
        )
        .child(meta)
        .on_press(move |s: &mut State| s.open_remote(id.clone()))
}

fn remote_session(s: &State, p: &Palette) -> El {
    let id = s.remote.open_id.clone().unwrap_or_default();
    let detail = s.remote.detail.as_ref();
    let title = detail
        .map(|d| d.title.clone())
        .filter(|t| !t.is_empty())
        .or_else(|| {
            s.remote
                .info
                .sessions
                .iter()
                .find(|x| x.id == id)
                .map(|x| x.title.clone())
        })
        .unwrap_or_else(|| "Tâche".into());
    let busy = detail.map(|d| d.busy).unwrap_or_else(|| {
        s.remote
            .info
            .sessions
            .iter()
            .find(|x| x.id == id)
            .map(|x| x.busy)
            .unwrap_or(false)
    });
    let mut page = col().key("remote-session").w_full().h_full();
    page = page.child(remote_header(s, p, true, false));
    page = page.child(
        row()
            .w_full()
            .px(18.0)
            .pb(8.0)
            .gap(8.0)
            .center_y()
            .child(
                text(title)
                    .font(book(24.0))
                    .color(p.ink)
                    .truncate()
                    .grow(1.0),
            )
            .child(dot(if busy { p.live } else { p.success() }, 7.0)),
    );
    let mut list = col()
        .key("remote-messages")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: true });
    let mut inner = col().w_full().px(16.0).pt(6.0).pb(18.0).gap(20.0);
    if let Some(detail) = detail {
        if detail.messages.is_empty() {
            inner = inner.child(
                text("Aucun message dans cette tâche.")
                    .font(style(13.0, 400.0))
                    .color(p.quiet),
            );
        }
        for (i, message) in detail.messages.iter().enumerate() {
            inner = inner.child(remote_message(i, message, p));
        }
        if detail.messages.is_empty() && busy {
            inner = inner.child(
                text("L’agent démarre sur le PC…")
                    .font(mono(11.0, 400.0))
                    .color(p.warning()),
            );
        }
    } else if s.remote.loading_detail {
        inner = inner.child(
            row().gap(8.0).center_y().child(dot(p.live, 7.0)).child(
                text("Chargement de la tâche…")
                    .font(mono(11.0, 400.0))
                    .color(p.secondary),
            ),
        );
    } else {
        inner = inner.child(
            text("Sélectionnez une tâche ou actualisez.")
                .font(style(13.0, 400.0))
                .color(p.quiet),
        );
    }
    list = list.child(inner);
    page = page.child(list);
    if let Some(error) = &s.remote.error {
        page = page.child(row().w_full().px(14.0).pb(6.0).child(error_banner(
            error,
            "remote-error",
            p,
            |s| s.dismiss_remote_error(),
        )));
    }
    page = page.child(
        row()
            .w_full()
            .px(14.0)
            .pb(8.0)
            .child(remote_composer(s, p, busy)),
    );
    page
}

fn remote_message(index: usize, message: &RemoteMessage, p: &Palette) -> El {
    if message.role == "user" {
        let mut bubble = col()
            .key(format!("remote-user-{index}"))
            .max_w(320.0)
            .padding(12.0)
            .gap(4.0)
            .fill(p.c(0.055))
            .radius(15.0)
            .border(0.5, p.edge());
        if message.plan {
            bubble = bubble.child(chip("Plan", true, p));
        }
        return row().w_full().justify_end().child(
            bubble.child(
                text(if message.content.is_empty() {
                    "…"
                } else {
                    message.content.as_str()
                })
                .font(style(15.5, 400.0).lh(23.0))
                .color(p.ink)
                .selectable(true)
                .wrap(),
            ),
        );
    }
    let mut c = col()
        .key(format!("remote-assistant-{index}"))
        .w_full()
        .gap(9.0);
    // Activity parts: reasoning, tool calls and engine/generation progress in order.
    let mut rendered_tool = std::collections::HashSet::new();
    for part in &message.parts {
        match part.kind.as_str() {
            "thinking" if !part.text.trim().is_empty() => {
                let elapsed = part
                    .elapsed
                    .filter(|e| e.is_finite() && *e >= 0.0)
                    .map(|e| format!(" · {:.0} s", e))
                    .unwrap_or_default();
                c = c.child(
                    col()
                        .w_full()
                        .gap(4.0)
                        .child(
                            text(format!("Raisonnement{elapsed}"))
                                .font(mono(10.0, 500.0))
                                .color(p.quiet),
                        )
                        .child(
                            text(part.text.clone())
                                .font(style(12.5, 400.0).lh(19.0))
                                .color(p.secondary)
                                .selectable(true)
                                .max_lines(12)
                                .wrap(),
                        ),
                );
            }
            "tool" => {
                if let Some(tool_id) = &part.tool_id
                    && rendered_tool.insert(tool_id.clone())
                {
                    if let Some(activity) =
                        message.tool_activities.iter().find(|a| &a.id == tool_id)
                    {
                        c = c.child(tool_row(activity, p));
                    } else {
                        c = c.child(
                            text(format!("Outil · {}", tool_id))
                                .font(mono(10.5, 500.0))
                                .color(p.secondary),
                        );
                    }
                }
            }
            "processing" if !part.text.trim().is_empty() => {
                let color = if part.interrupted {
                    p.failure()
                } else {
                    p.live
                };
                c = c.child(
                    row()
                        .w_full()
                        .gap(7.0)
                        .center_y()
                        .child(dot(color, 6.0))
                        .child(
                            text(part.text.clone())
                                .font(mono(10.5, 500.0))
                                .color(color)
                                .wrap(),
                        ),
                );
            }
            _ => {}
        }
    }
    // Tool activities that have no matching part (older saves, direct tool calls).
    for activity in &message.tool_activities {
        if !rendered_tool.contains(&activity.id) {
            c = c.child(tool_row(activity, p));
        }
    }
    if let Some(part) = message.parts.iter().find(|part| part.kind == "answer")
        && !part.text.is_empty()
        && message.content.is_empty()
    {
        c = c.child(answer_text(&part.text, message.streaming, p));
    }
    if !message.content.is_empty() {
        c = c.child(answer_text(&message.content, message.streaming, p));
    } else if message.streaming && message.parts.iter().all(|x| x.kind != "processing") {
        c = c.child(
            row()
                .gap(8.0)
                .center_y()
                .child(dot(p.live, 6.0))
                .child(text("L’agent écrit…").font(mono(10.5, 400.0)).color(p.live)),
        );
    }
    if let Some(error) = &message.error {
        c = c.child(
            text(error.clone())
                .font(style(12.5, 400.0))
                .color(p.failure())
                .wrap(),
        );
    }
    if let Some(speed) = message.stats.as_ref().and_then(message_speed) {
        c = c.child(text(speed).font(mono(10.0, 400.0)).color(p.quiet));
    }
    c
}

fn answer_text(content: &str, streaming: bool, p: &Palette) -> El {
    let mut t = text(content.to_string())
        .font(style(15.5, 400.0).lh(24.0))
        .color(p.ink)
        .selectable(true)
        .wrap();
    if streaming {
        t = t.key("streaming-answer");
    }
    t
}

fn message_speed(stats: &serde_json::Value) -> Option<String> {
    let rate = stats
        .get("decode_tokens_per_second")
        .and_then(serde_json::Value::as_f64)
        .or_else(|| stats.get("decode_tps").and_then(serde_json::Value::as_f64))?;
    rate.is_finite().then(|| format!("{rate:.1} tok/s"))
}

fn tool_row(activity: &crate::remote::ToolActivity, p: &Palette) -> El {
    let (symbol, color) = match activity.state.as_str() {
        "running" => ("●", p.live),
        "complete" => ("✓", p.success()),
        "failed" => ("✕", p.failure()),
        _ => ("○", p.quiet),
    };
    let name = match activity.tool_name.as_str() {
        "read_file" | "read" | "read_text_file" => "Lecture",
        "write_file" | "write" => "Écriture",
        "edit" => "Modification",
        "run" | "run_command" | "bash" | "shell" => "Commande",
        "grep" | "search" => "Recherche",
        "glob" | "glob_files" | "find" => "Fichiers",
        "ls" | "list_files" => "Dossier",
        other => other,
    };
    let detail = activity
        .arguments
        .as_deref()
        .map(one_line_args)
        .filter(|s| !s.is_empty())
        .or_else(|| activity.result.as_deref().map(one_line_args));
    let source = activity.server_name.clone().unwrap_or_else(|| {
        if activity.tool_name.contains('.') {
            activity
                .tool_name
                .split('.')
                .next()
                .unwrap_or("")
                .to_string()
        } else {
            String::new()
        }
    });
    let state_text = match activity.state.as_str() {
        "running" => "en cours",
        "complete" => "terminé",
        "failed" => "échec",
        _ => "",
    };
    let mut details = col()
        .grow(1.0)
        .shrink()
        .gap(2.0)
        .child(
            row()
                .gap(6.0)
                .center_y()
                .child(text(name.to_string()).font(style(12.5, 500.0)).color(p.ink))
                .child(text(source).font(mono(9.5, 400.0)).color(p.quiet))
                .child(text(state_text).font(mono(9.5, 500.0)).color(color)),
        )
        .child(
            text(detail.unwrap_or_default())
                .font(mono(10.0, 400.0))
                .color(p.secondary)
                .max_lines(3)
                .wrap(),
        );
    if let Some(result) = activity.result.as_deref().filter(|r| !r.trim().is_empty()) {
        details = details.child(
            text(one_line_args(result).chars().take(160).collect::<String>())
                .font(mono(9.5, 400.0))
                .color(p.quiet)
                .max_lines(3)
                .wrap(),
        );
    }
    row()
        .key(format!("tool-{}", activity.id))
        .w_full()
        .gap(8.0)
        .items_start()
        .padding(10.0)
        .fill(p.c(0.03))
        .radius(10.0)
        .border(0.5, p.edge())
        .child(text(symbol).font(style(12.0, 600.0)).color(color).pt(1.0))
        .child(details)
}

fn one_line_args(s: &str) -> String {
    let collapsed: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = collapsed.chars();
    let truncated: String = chars.by_ref().take(140).collect();
    if chars.next().is_some() {
        format!("{truncated}…")
    } else {
        collapsed
    }
}

fn remote_composer(s: &State, p: &Palette, busy: bool) -> El {
    let prompt_empty = s.remote.session_prompt.text.trim().is_empty();
    let can_send = s.remote.connected && !busy && !prompt_empty;
    let mut input = field(
        &s.remote.session_prompt,
        style(15.0, 400.0).lh(22.0),
        "Écrire au PC…",
        p,
    )
    .key("remote-composer")
    .label("Message à l’agent")
    .min_h(42.0)
    .pt(11.0)
    .pb(8.0)
    .fill(Color::TRANSPARENT)
    .border(0.0, Color::TRANSPARENT)
    .on_edit(|s: &mut State| &mut s.remote.session_prompt)
    .on_submit(|s: &mut State, _tx: &mut Tx| s.send_remote_message());
    if !s.remote.connected || busy {
        input = input.disabled(true).opacity(0.7);
    }
    let button = if busy {
        el().key("remote-stop")
            .role("button")
            .focusable(true)
            .label("Arrêter la tâche")
            .size(38.0, 38.0)
            .radius(12.0)
            .center()
            .fill(p.ink)
            .child(text("■").font(style(15.0, 600.0)).color(p.on_accent))
            .on_press(|s: &mut State| s.stop_remote())
    } else {
        let mut b = el()
            .key("remote-send")
            .role("button")
            .focusable(true)
            .label("Envoyer à l’agent")
            .size(38.0, 38.0)
            .radius(19.0)
            .center()
            .fill(if can_send { p.ink } else { p.ink.alpha(0.16) })
            .child(text("↑").font(style(16.0, 600.0)).color(if can_send {
                p.on_accent
            } else {
                p.ink.alpha(0.38)
            }))
            .on_press(|s: &mut State| s.send_remote_message());
        if !can_send {
            b = b.disabled(true);
        }
        b
    };
    col()
        .w_full()
        .padding(10.0)
        .gap(6.0)
        .fill(p.composer)
        .radius(18.0)
        .border(1.0, p.edge())
        .shadow(6.0, 18.0, Color::BLACK.alpha(0.22))
        .child(input)
        .child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .pl(2.0)
                .child(
                    mode_pill("Agent", !s.remote.session_plan, p).on_press(|s: &mut State| {
                        s.remote.session_plan = false;
                    }),
                )
                .child(
                    mode_pill("Plan", s.remote.session_plan, p).on_press(|s: &mut State| {
                        s.remote.session_plan = true;
                    }),
                )
                .child(
                    text(if busy {
                        "L’agent travaille sur le PC…"
                    } else {
                        "Réponse et outils en direct"
                    })
                    .font(mono(9.5, 400.0))
                    .color(if busy { p.live } else { p.quiet })
                    .truncate()
                    .grow(1.0),
                )
                .child(button),
        )
}

// MARK: Settings

fn settings_page(s: &State, p: &Palette) -> El {
    let mut scroll = col()
        .key("settings-page")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    let mut body = col().w_full().px(16.0).pt(12.0).pb(28.0).gap(20.0);
    body = body.child(
        row()
            .w_full()
            .h(46.0)
            .center_y()
            .gap(10.0)
            .child(brand(p, true))
            .child(text("Réglages").font(book(24.0)).color(p.ink)),
    );
    // Appearance
    body = body.child(
        col()
            .w_full()
            .gap(8.0)
            .child(section_title("APPARENCE", p))
            .child(
                card(p)
                    .gap(12.0)
                    .child(text("Thème").font(style(13.0, 500.0)).color(p.ink))
                    .child(
                        row()
                            .w_full()
                            .gap(6.0)
                            .children(ThemePref::ALL.into_iter().map(|theme| {
                                let selected = s.prefs.theme == theme;
                                row()
                                    .key(format!("theme-{}", theme.title()))
                                    .role("button")
                                    .focusable(true)
                                    .label(theme.title().to_string())
                                    .grow(1.0)
                                    .h(34.0)
                                    .center()
                                    .radius(10.0)
                                    .fill(if selected { p.signal } else { p.c(0.045) })
                                    .hover_fill(if selected { p.signal } else { p.c(0.08) })
                                    .child(
                                        text(theme.title())
                                            .font(style(12.5, if selected { 600.0 } else { 450.0 }))
                                            .color(if selected {
                                                p.on_accent
                                            } else {
                                                p.secondary
                                            }),
                                    )
                                    .on_press(move |s: &mut State| s.set_theme(theme))
                            })),
                    )
                    .child(
                        text("Estampe · la direction artistique Woodcut de Rune Desktop 3.")
                            .font(mono(10.0, 400.0))
                            .color(p.quiet)
                            .wrap(),
                    ),
            ),
    );
    // Phone / PC connection
    let mut conn = card(p).gap(10.0);
    if let Some(url) = &s.remote.saved_url {
        conn = conn
            .child(
                row()
                    .gap(8.0)
                    .center_y()
                    .child(dot(
                        if s.remote.connected {
                            p.success()
                        } else {
                            p.quiet
                        },
                        7.0,
                    ))
                    .child(
                        text(url.clone())
                            .font(mono(11.5, 400.0))
                            .color(p.ink)
                            .truncate()
                            .grow(1.0),
                    ),
            )
            .child(
                text(if s.remote.connected {
                    "PC connecté · les tâches se synchronisent automatiquement"
                } else {
                    "PC associé · ouvrez l’onglet Agent pour vous reconnecter"
                })
                .font(style(12.0, 400.0))
                .color(p.secondary),
            )
            .child(
                row()
                    .gap(8.0)
                    .child(
                        action_button(
                            "settings-reconnect",
                            "Reconnecter",
                            false,
                            !s.remote.connected,
                            p,
                        )
                        .on_press(|s: &mut State| {
                            s.tab = Tab::Remote;
                            s.connect_remote();
                        }),
                    )
                    .child(
                        action_button("settings-forget", "Oublier", false, true, p)
                            .on_press(|s: &mut State| s.disconnect_remote()),
                    ),
            );
    } else {
        conn = conn
            .child(text("Aucun PC associé").font(style(13.0, 500.0)).color(p.ink))
            .child(
                text("Ouvrez Rune Desktop sur le Mac → Server → Téléphone, puis connectez-vous dans l’onglet Agent.")
                    .font(style(12.0, 400.0).lh(18.0))
                    .color(p.secondary)
                    .wrap(),
            );
    }
    body = body.child(
        col()
            .w_full()
            .gap(8.0)
            .child(section_title("TÉLÉPHONE ↔ PC", p))
            .child(conn),
    );
    // Local model
    let saved = saved_model_status(s);
    let model_path = s.prefs.local_model.clone();
    let mut local_card = card(p).gap(10.0);
    local_card = local_card
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(dot(engine_dot_color(s, p), 7.0))
                .child(
                    text(match (s.local.ready, saved) {
                        (true, _) => "LFM3 chargé sur ce téléphone",
                        (false, true) => "Modèle enregistré prêt à charger",
                        (false, false) => "Aucun modèle local",
                    })
                    .font(style(13.0, 500.0))
                    .color(p.ink)
                    .grow(1.0),
                ),
        )
        .child(
            text(
                model_path
                    .as_deref()
                    .and_then(|p| std::path::Path::new(p).file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Importez un dossier EXL3 4bpw ou 8bpw".into()),
            )
            .font(mono(10.5, 400.0))
            .color(p.secondary)
            .wrap(),
        )
        .child(
            text(format!("Appareil : {}", s.local.device))
                .font(mono(10.0, 400.0))
                .color(p.quiet)
                .wrap(),
        )
        .child(
            row().w_full().gap(8.0).children([
                action_button("settings-import", "Importer", false, !s.local.busy, p)
                    .on_press(|s: &mut State, tx: &mut Tx| s.import_local(tx)),
                action_button("settings-load", "Charger", true, saved && !s.local.busy, p)
                    .on_press(|s: &mut State| s.load_saved_local()),
                action_button(
                    "settings-benchmark",
                    "Benchmark",
                    false,
                    s.local.ready && !s.local.busy,
                    p,
                )
                .on_press(|s: &mut State| s.benchmark_local()),
            ]),
        )
        .child(
            row().w_full().gap(8.0).children([
                action_button(
                    "settings-new-chat",
                    "Nouvelle discussion",
                    false,
                    !s.local.busy,
                    p,
                )
                .on_press(|s: &mut State| s.new_local_chat()),
                action_button(
                    "settings-copy-diag",
                    "Copier le diagnostic",
                    false,
                    s.local.diagnostics.is_some(),
                    p,
                )
                .on_press(|s: &mut State, tx: &mut Tx| s.copy_diagnostics(tx)),
            ]),
        );
    if let Some(error) = &s.local.error {
        local_card = local_card.child(
            text(error.clone())
                .font(style(12.0, 400.0))
                .color(p.failure())
                .wrap(),
        );
    }
    body = body.child(
        col()
            .w_full()
            .gap(8.0)
            .child(section_title("LFM3 LOCAL", p))
            .child(local_card),
    );
    // Engine options
    body = body.child(
        col()
            .w_full()
            .gap(8.0)
            .child(section_title("OPTIONS DU MOTEUR LFM3", p))
            .child(
                card(p).gap(2.0)
                    .child(text("Les changements s’appliquent au prochain chargement du modèle. Performances ≠ parité numériquement validée sur tous les appareils.")
                        .font(mono(9.5, 400.0))
                        .color(p.quiet)
                        .wrap())
                    .children(engine_option_rows(s, p)),
            ),
    );
    body = body.child(
        col()
            .w_full()
            .gap(8.0)
            .child(section_title("À PROPOS", p))
            .child(
                card(p)
                    .child(text("Rune Mobile 1.0.0").font(style(13.0, 500.0)).color(p.ink))
                    .child(
                        text("Interface Rune (Rust) · direction artistique Estampe de Rune Desktop 3 · LFM3 1.7B EXL3 local sur Vulkan · compagnon de l’agent Rune Desktop.")
                            .font(style(12.0, 400.0).lh(18.0))
                            .color(p.secondary)
                            .wrap(),
                    ),
            ),
    );
    scroll = scroll.child(body);
    scroll
}

fn engine_option_rows(s: &State, p: &Palette) -> Vec<El> {
    let perf = &s.prefs.performance;
    let mut rows = Vec::new();
    let mut cycle =
        |key: &str, title: &str, value: String, update: fn(&mut PerformanceSettings)| {
            rows.push(
                row()
                    .key(format!("perf-{key}"))
                    .role("button")
                    .focusable(true)
                    .label(format!("{title} : {value}"))
                    .w_full()
                    .py(10.0)
                    .gap(10.0)
                    .center_y()
                    .hover_fill(p.c(0.04))
                    .child(
                        text(title.to_string())
                            .font(style(13.0, 450.0))
                            .color(p.ink)
                            .grow(1.0),
                    )
                    .child(
                        text(value)
                            .font(mono(11.0, 500.0))
                            .color(p.ink)
                            .px(9.0)
                            .py(4.0)
                            .radius(7.0)
                            .fill(p.c(0.06)),
                    )
                    .on_press(move |s: &mut State| {
                        update(&mut s.prefs.performance);
                        s.save_prefs();
                        s.engine_option_changed();
                    }),
            );
        };
    cycle("split-k", "Split-K", perf.split_k.to_string(), |x| {
        x.split_k = next_in(x.split_k, &[1, 2, 4, 8]);
    });
    cycle("ffn-k4", "FFN K4", split_label(perf.ffn_k4_split), |x| {
        x.ffn_k4_split = next_in(x.ffn_k4_split, &[0, 1, 2, 4, 8]);
    });
    cycle("ffn-k5", "FFN K5", split_label(perf.ffn_k5_split), |x| {
        x.ffn_k5_split = next_in(x.ffn_k5_split, &[0, 1, 2, 4, 8]);
    });
    cycle(
        "layer-batch",
        "Couches par lot",
        perf.layer_batch.to_string(),
        |x| {
            x.layer_batch = next_in(x.layer_batch, &[1, 2, 4, 8, 12, 24]);
        },
    );
    cycle(
        "head-rows",
        "Lignes de tête",
        perf.head_rows.to_string(),
        |x| {
            x.head_rows = next_in(x.head_rows, &[1, 2, 4, 8]);
        },
    );
    type ToggleSpec = (
        &'static str,
        &'static str,
        bool,
        fn(&mut PerformanceSettings),
    );
    let toggles: Vec<ToggleSpec> = vec![
        ("fast-head", "Tête expérimentale", perf.fast_head, |x| {
            x.fast_head = !x.fast_head
        }),
        (
            "gpu-conv",
            "Couches convolution GPU",
            perf.gpu_conv_layer,
            |x| x.gpu_conv_layer = !x.gpu_conv_layer,
        ),
        (
            "gpu-attn",
            "Couches attention GPU",
            perf.gpu_attention_layer,
            |x| x.gpu_attention_layer = !x.gpu_attention_layer,
        ),
        (
            "coop-k5",
            "Kernel K5 coopératif",
            perf.cooperative_k5,
            |x| x.cooperative_k5 = !x.cooperative_k5,
        ),
        ("mcg", "MCG spécialisé", perf.specialized_mcg, |x| {
            x.specialized_mcg = !x.specialized_mcg
        }),
        ("gpu-greedy", "Sélection GPU", perf.gpu_greedy, |x| {
            x.gpu_greedy = !x.gpu_greedy
        }),
        (
            "parallel-norm",
            "Normalisations parallèles",
            perf.parallel_norm,
            |x| x.parallel_norm = !x.parallel_norm,
        ),
        (
            "subgroup-head",
            "Réduction subgroup",
            perf.subgroup_head,
            |x| x.subgroup_head = !x.subgroup_head,
        ),
        ("wave-head", "Tête une wave/ligne", perf.wave_head, |x| {
            x.wave_head = !x.wave_head
        }),
        ("vector-head", "Tête vectorisée", perf.vector_head, |x| {
            x.vector_head = !x.vector_head
        }),
        ("unroll2", "Boucle K4/K5 ×2", perf.unroll2, |x| {
            x.unroll2 = !x.unroll2
        }),
        ("fused-norm", "Fusion RMSNorm", perf.fused_norm, |x| {
            x.fused_norm = !x.fused_norm
        }),
        (
            "subgroup-norm",
            "RMSNorm subgroup",
            perf.subgroup_norm,
            |x| x.subgroup_norm = !x.subgroup_norm,
        ),
        ("multiwave", "EXL3 multiwave", perf.exl3_multiwave, |x| {
            x.exl3_multiwave = !x.exl3_multiwave
        }),
        ("packed4", "EXL3 4 waves/groupe", perf.exl3_packed4, |x| {
            x.exl3_packed4 = !x.exl3_packed4
        }),
        ("coop-k6", "EXL3 K6 coopératif", perf.cooperative_k6, |x| {
            x.cooperative_k6 = !x.cooperative_k6
        }),
        (
            "shuffle-hadamard",
            "Hadamard shuffle",
            perf.shuffle_hadamard,
            |x| x.shuffle_hadamard = !x.shuffle_hadamard,
        ),
        (
            "gpu-timestamps",
            "Profilage GPU",
            perf.gpu_timestamps,
            |x| x.gpu_timestamps = !x.gpu_timestamps,
        ),
    ];
    for (key, title, on, update) in toggles {
        rows.push(
            row()
                .key(format!("perf-{key}"))
                .role("switch")
                .focusable(true)
                .label(format!("{title} : {}", if on { "oui" } else { "non" }))
                .checked(on)
                .w_full()
                .py(10.0)
                .gap(10.0)
                .center_y()
                .hover_fill(p.c(0.04))
                .child(
                    text(title.to_string())
                        .font(style(13.0, 450.0))
                        .color(p.ink)
                        .grow(1.0),
                )
                .child(
                    text(if on { "Oui" } else { "Non" })
                        .font(mono(11.0, 500.0))
                        .color(if on { p.on_accent } else { p.secondary })
                        .px(10.0)
                        .py(4.0)
                        .radius(9.0)
                        .fill(if on { p.signal } else { p.c(0.06) }),
                )
                .on_press(move |s: &mut State| {
                    update(&mut s.prefs.performance);
                    s.save_prefs();
                    s.engine_option_changed();
                }),
        );
    }
    rows
}

fn next_in(current: i32, values: &[i32]) -> i32 {
    let pos = values.iter().position(|v| *v == current).unwrap_or(0);
    values[(pos + 1) % values.len()]
}

fn split_label(value: i32) -> String {
    if value == 0 {
        "global".into()
    } else {
        value.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    fn render(s: &State, dark: bool) -> Runtime<State> {
        let mut rt = Runtime::new(State::for_test(), view, (390.0, 844.0), Env::new(dark, 3.0));
        rt.set_safe_area([28.0, 0.0, 20.0, 0.0]);
        let _ = s;
        rt
    }

    #[test]
    fn home_shows_greeting_and_landscape() {
        let mut state = State::for_test();
        state.prefs.theme = ThemePref::Dark;
        let mut rt = Runtime::new(state, view, (390.0, 844.0), Env::new(true, 3.0));
        rt.frame(0.0);
        assert!(rt.find("local-greeting").is_some());
        assert!(rt.find("local-composer").is_some());
        assert!(rt.find("tab-local").is_some());
        assert!(rt.find("tab-agent").is_some());
    }

    #[test]
    fn tabs_switch_between_local_remote_and_settings() {
        let mut rt = render(&State::for_test(), true);
        rt.frame(0.0);
        let (x, y) = rt.find("tab-agent").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.016);
        assert_eq!(rt.state.tab, Tab::Remote);
        assert!(
            rt.find("remote-url").is_some(),
            "disconnected remote shows pairing fields"
        );
        let (x, y) = rt.find("tab-settings").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.033);
        assert_eq!(rt.state.tab, Tab::Settings);
        assert!(rt.find("settings-page").is_some());
        let (x, y) = rt.find("tab-local").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.05);
        assert_eq!(rt.state.tab, Tab::Local);
    }

    #[test]
    fn remote_session_renders_streaming_tools_and_controls() {
        use crate::remote::{RemoteEvent, RemoteInfo, SessionDetail, SessionSummary};
        use std::sync::mpsc::channel;
        let mut state = State::for_test();
        state.tab = Tab::Remote;
        // Apply a synthetic session state through the same fields the worker updates.
        state.remote.connected = true;
        state.remote.info = RemoteInfo {
            name: "Rune".into(),
            version: "3.0.7".into(),
            engine_state: "ready".into(),
            model: Some("LFM3".into()),
            busy: false,
            sessions: vec![SessionSummary {
                id: "s1".into(),
                title: "Tâche test".into(),
                preview: "Bonjour".into(),
                updated_at: "2026-12-22T10:00:00Z".into(),
                created_at: "".into(),
                message_count: 2,
                agent: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut rt = Runtime::new(state, view, (390.0, 844.0), Env::new(true, 3.0));
        rt.frame(0.0);
        assert!(rt.find("remote-prompt").is_some());
        assert!(rt.find("session-s1").is_some());
        let (x, y) = rt.find("session-s1").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.016);
        // Open state was set by the handler; inject the detail event that the worker delivers.
        rt.state.remote.detail = Some(SessionDetail {
            id: "s1".into(),
            title: "Tâche test".into(),
            busy: true,
            status: "generating".into(),
            messages: vec![
                RemoteMessage {
                    id: "u1".into(),
                    role: "user".into(),
                    content: "Fais un plan".into(),
                    plan: true,
                    ..Default::default()
                },
                RemoteMessage {
                    id: "a1".into(),
                    role: "assistant".into(),
                    content: "Je lis le fichier".into(),
                    streaming: true,
                    parts: vec![
                        crate::remote::Part {
                            id: "p1".into(),
                            kind: "tool".into(),
                            tool_id: Some("t1".into()),
                            ..Default::default()
                        },
                        crate::remote::Part {
                            id: "p2".into(),
                            kind: "processing".into(),
                            text: "Lecture de a.rs".into(),
                            ..Default::default()
                        },
                    ],
                    tool_activities: vec![crate::remote::ToolActivity {
                        id: "t1".into(),
                        tool_name: "read_file".into(),
                        state: "running".into(),
                        arguments: Some("{\"path\":\"a.rs\"}".into()),
                        ..Default::default()
                    }],
                    stats: Some(serde_json::json!({"decode_tps": 12.5})),
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
        rt.invalidate();
        rt.frame(0.032);
        assert!(rt.find("remote-messages").is_some());
        assert!(rt.find("remote-stop").is_some());
        assert!(rt.find("remote-composer").is_some());
        let (x, y) = rt.find("remote-back").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.05);
        assert!(rt.state.remote.open_id.is_none());
        let _ = (channel::<RemoteEvent>(), RemoteEvent::Disconnected);
    }

    #[test]
    fn settings_theme_and_engine_toggle_update_state() {
        let mut state = State::for_test();
        state.tab = Tab::Settings;
        let mut rt = Runtime::new(state, view, (390.0, 844.0), Env::new(true, 3.0));
        rt.frame(0.0);
        let (x, y) = rt.find("theme-Clair").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.016);
        assert_eq!(rt.state.prefs.theme, ThemePref::Light);
        // Scroll to the Split-K row via its synthetic scroll container.
        let (x, y) = rt.find("perf-split-k").unwrap();
        let before = rt.state.prefs.performance.split_k;
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.032);
        assert_ne!(rt.state.prefs.performance.split_k, before);
    }
}
