//! Zero-terminal sign-in UI for Antigravity, Claude, and ChatGPT subscriptions,
//! plus the localhost PKCE/SAS browser sign-in & AG-UI bridge controls.

use super::{
    parts::{hint, title, trouble, Chips},
    seen::{Deed, Seen},
    AskPanel,
};
use crate::{
    host::signin::{SignInState, SubscriptionProvider},
    theme::{self, size},
    ui::widgets::{line, paint::lamp, switch, Button, Icon},
};
use eframe::egui::{pos2, vec2, Align2, Rect, Ui};

impl AskPanel {
    /// Draw subscription sign-in cards and browser bridge controls inside the Sound design panel.
    pub(super) fn signin_page(&mut self, ui: &mut Ui, seen: &Seen, deeds: &mut Vec<Deed>) {
        hint(
            ui,
            "Sign in with your own Antigravity, Claude, or ChatGPT subscription — no API key and no terminal needed.",
        );
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if Button::new("Check accounts")
                .icon(Icon::Reset)
                .show(ui)
                .clicked()
            {
                deeds.push(Deed::RefreshAccounts);
            }
            if seen.subscription.is_some()
                && Button::new("Sound design").answer().show(ui).clicked()
            {
                deeds.push(Deed::Go(crate::ui::AskPage::Ask));
            }
        });
        if let Some(note) = seen.signout_note {
            ui.add_space(10.0);
            hint(ui, note);
        }
        ui.add_space(16.0);

        for provider in SubscriptionProvider::ALL {
            self.provider_card(ui, seen, provider, deeds);
            ui.add_space(14.0);
        }

        ui.add_space(8.0);
        self.bridge_section(ui, seen, deeds);
    }

    /// Draw one subscription provider card with status lamp, login actions, device code, and model picker.
    fn provider_card(
        &mut self,
        ui: &mut Ui,
        seen: &Seen,
        provider: SubscriptionProvider,
        deeds: &mut Vec<Deed>,
    ) {
        let status = seen.accounts.iter().find(|a| a.provider == provider);
        let installed = status.is_some_and(|a| a.installed);
        let signed_in = status.is_some_and(|a| a.signed_in);
        let flow = seen
            .flows
            .iter()
            .find(|f| f.provider == provider)
            .map(|f| &f.state);
        let active = seen
            .subscription
            .as_ref()
            .is_some_and(|s| s.provider == provider);

        // Header line with lamp, name, and right-aligned status tag.
        let (_, head) = ui.allocate_space(vec2(ui.available_width(), 34.0));
        let y = head.center().y;
        lamp(ui.painter(), pos2(head.left() - 13.0, y), signed_in, 1.0);
        let tag = if active {
            "In use"
        } else if signed_in {
            "Signed in"
        } else if installed {
            "Ready"
        } else {
            "Not installed"
        };
        let tag_color = if active || signed_in {
            theme::IVORY
        } else {
            theme::QUIET
        };
        let end = line(
            ui.painter(),
            head.right_center(),
            Align2::RIGHT_CENTER,
            tag,
            &theme::text(size::SMALL),
            tag_color,
            140.0,
        );
        line(
            ui.painter(),
            pos2(head.left(), y),
            Align2::LEFT_CENTER,
            provider.name(),
            &theme::medium(size::LABEL),
            theme::IVORY,
            (end.left() - head.left() - 8.0).max(40.0),
        );

        let desc = status
            .and_then(|a| a.detail.as_deref())
            .unwrap_or_else(|| provider.login_hint());
        hint(ui, desc);
        ui.add_space(8.0);

        match flow {
            Some(SignInState::Waiting {
                url,
                device_code,
                note,
            }) => {
                hint(ui, note);
                if let Some(code) = device_code {
                    ui.add_space(8.0);
                    let row = ui.allocate_space(vec2(ui.available_width(), 52.0)).1;
                    line(
                        ui.painter(),
                        row.left_center(),
                        Align2::LEFT_CENTER,
                        code,
                        &theme::medium(22.0),
                        theme::IVORY,
                        row.width() - 110.0,
                    );
                    let copy_rect =
                        Rect::from_min_max(pos2(row.right() - 104.0, row.top()), row.max);
                    if Button::new("Copy").at(ui, copy_rect).clicked() {
                        ui.ctx().copy_text(code.clone());
                    }
                }
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if let Some(link) = url {
                        if Button::new("Open sign-in link").answer().show(ui).clicked() {
                            deeds.push(Deed::Page(link.clone()));
                        }
                    }
                    if Button::new("Cancel").show(ui).clicked() {
                        deeds.push(Deed::CancelSubSignIn(provider));
                    }
                });
            }
            Some(SignInState::Failed { message }) => {
                trouble(ui, message);
                ui.add_space(6.0);
                if Button::new("Try again").answer().show(ui).clicked() {
                    deeds.push(Deed::StartSubSignIn(provider));
                }
            }
            _ => {
                ui.horizontal_wrapped(|ui| {
                    if !installed {
                        if Button::new("Install").show(ui).clicked() {
                            deeds.push(Deed::Page(provider.install_url().into()));
                        }
                    } else if signed_in {
                        if !active
                            && Button::new("Use for Sound design")
                                .answer()
                                .show(ui)
                                .clicked()
                        {
                            let model = status
                                .map(|s| s.default_model.clone())
                                .unwrap_or_else(|| provider.default_model().to_owned());
                            deeds.push(Deed::UseSubscription(Some((provider, model))));
                        }
                        if Button::new("Sign out").ink(theme::QUIET).show(ui).clicked() {
                            deeds.push(Deed::SubSignOut(provider));
                        }
                    } else if Button::new("Sign in").answer().show(ui).clicked() {
                        deeds.push(Deed::StartSubSignIn(provider));
                    }
                });
            }
        }

        if active {
            let models: Vec<&str> = status
                .map(|s| s.models.iter().map(String::as_str).collect())
                .unwrap_or_else(|| provider.fallback_models().to_vec());
            let selected = seen
                .subscription
                .as_ref()
                .map(|s| s.effective_model())
                .unwrap_or_else(|| provider.default_model());
            if !models.is_empty() {
                ui.add_space(8.0);
                let chips = Chips::new(ui, &models, ui.cursor().min, ui.available_width());
                ui.allocate_space(vec2(ui.available_width(), chips.height));
                for (name, place) in models.iter().zip(&chips.places) {
                    if Button::new(name)
                        .open(*name == selected)
                        .at(ui, *place)
                        .clicked()
                    {
                        deeds.push(Deed::SubModel((*name).to_owned()));
                    }
                }
            }
        }
    }

    /// Draw the localhost PKCE/SAS browser bridge toggle, pending approvals, and paired origins.
    fn bridge_section(&mut self, ui: &mut Ui, seen: &Seen, deeds: &mut Vec<Deed>) {
        title(ui, "Bridge for the browser app");
        ui.add_space(size::GAP);
        let desc = "Lets the browser app use the subscriptions you are signed in to here, once a code has matched on both sides. Only programs on this computer can reach it (127.0.0.1:47621).";
        if let Some(on) = switch(
            ui,
            "Allow browser sign-in bridge",
            desc,
            seen.bridge.running || seen.bridge_enabled,
        ) {
            deeds.push(Deed::BridgeToggle(on));
        }
        if let Some(err) = &seen.bridge.error {
            ui.add_space(8.0);
            trouble(ui, err);
        }
        if seen.bridge.running {
            let now = ui.input(|i| i.time);
            if now >= self.bridge_poll_at {
                self.bridge_poll_at = now + 1.5;
                deeds.push(Deed::BridgeRefresh);
            }
            ui.ctx().request_repaint_after_secs(1.5);
            ui.add_space(8.0);
            hint(ui, &format!("Listening at {}", seen.bridge.address));
        }
        if !seen.bridge.pending.is_empty() {
            ui.add_space(12.0);
            title(ui, "Waiting for approval");
            for item in &seen.bridge.pending {
                ui.add_space(8.0);
                hint(ui, &format!("{} — code {}", item.origin, item.sas_code));
                ui.horizontal(|ui| {
                    if Button::new("Approve").answer().show(ui).clicked() {
                        deeds.push(Deed::BridgeDecide {
                            pair_id: item.pair_id.clone(),
                            approve: true,
                            remember: true,
                        });
                    }
                    if Button::new("Deny").show(ui).clicked() {
                        deeds.push(Deed::BridgeDecide {
                            pair_id: item.pair_id.clone(),
                            approve: false,
                            remember: false,
                        });
                    }
                });
            }
        }
        if !seen.bridge.paired.is_empty() {
            ui.add_space(12.0);
            title(ui, "Paired websites");
            for entry in &seen.bridge.paired {
                ui.add_space(6.0);
                let row = ui.allocate_space(vec2(ui.available_width(), 48.0)).1;
                line(
                    ui.painter(),
                    row.left_center(),
                    Align2::LEFT_CENTER,
                    &entry.origin,
                    &theme::text(size::SMALL),
                    theme::IVORY,
                    row.width() - 96.0,
                );
                let btn_rect = Rect::from_min_max(pos2(row.right() - 88.0, row.top()), row.max);
                if Button::new("Revoke")
                    .ink(theme::QUIET)
                    .at(ui, btn_rect)
                    .clicked()
                {
                    deeds.push(Deed::BridgeRevoke(entry.origin.clone()));
                }
            }
        }
    }
}
