use freya::prelude::*;
use freya::query::MutationStateData;
use oneclient_auth::MinecraftAccount;

use crate::components::{
    Avatar, Button, Icon, IconType, OverlayPopup, TextInput, use_microsoft_login,
};
use crate::hooks::{
    AddElyByAccountKeys, try_default_account, use_add_elyby_account, use_current_account,
};
use crate::i18n::t;
use crate::routes::Route;
use crate::theme::{colors, rounded, text_size};
use crate::ui::border_all_color;
use crate::view::onboarding::{
    onboarding_illustration, onboarding_nav, onboarding_page, step_heading,
};

#[derive(PartialEq)]
pub struct OnboardingAccount;

impl Component for OnboardingAccount {
    fn render(&self) -> impl IntoElement {
        let account_query = use_current_account();
        let msa = use_microsoft_login();
        let add_elyby = use_add_elyby_account();
        let mut show_elyby = use_state(|| false);
        let mut closing_elyby = use_state(|| false);
        let mut elyby_username = use_state(String::new);
        let mut elyby_password = use_state(String::new);
        let mut elyby_two_factor = use_state(String::new);

        use_side_effect(move || {
            if !*closing_elyby.read() {
                return;
            }
            match &*add_elyby.read().state() {
                MutationStateData::Settled { res: Ok(_), .. } => {
                    closing_elyby.set(false);
                    show_elyby.set(false);
                    elyby_username.set(String::new());
                    elyby_password.set(String::new());
                    elyby_two_factor.set(String::new());
                }
                MutationStateData::Settled { res: Err(_), .. } => closing_elyby.set(false),
                _ => {}
            }
        });

        let on_confirm_elyby = move |_| {
            let username = elyby_username.peek().trim().to_string();
            let password = elyby_password.peek().clone();
            let two_factor = elyby_two_factor.peek().trim().to_string();
            if username.is_empty() || password.is_empty() {
                return;
            }
            add_elyby.mutate(AddElyByAccountKeys {
                username,
                password,
                two_factor_code: (!two_factor.is_empty()).then_some(two_factor),
            });
            closing_elyby.set(true);
        };

        let account = try_default_account(&account_query);
        let has_account = account.is_some();

        let content = rect()
            .vertical()
            .width(Size::fill())
            .spacing(24.)
            .child(step_heading(
                t("oneclient.onboarding.account.title"),
                t("oneclient.onboarding.account.subtitle"),
            ))
            .child(match &account {
                Some(account) => account_preview(account).into_element(),
                None => {
                    let start = msa.clone();
                    sign_in_card(
                        add_elyby.read().state().is_loading(),
                        msa.pending,
                        mutation_error(&add_elyby),
                        msa.error.clone(),
                        move |_| show_elyby.set(true),
                        move |_| start.start(),
                    )
                        .into_element()
                }
            })
            .into_element();

        let page = onboarding_page(
            onboarding_illustration(IconType::OnboardingAccount),
            content,
            onboarding_nav(
                Some(Route::OnboardingLanguage {}),
                Route::OnboardingBundlePicker {},
                has_account,
            ),
        );

        rect()
            .width(Size::fill())
            .height(Size::fill())
            .child(page)
            .maybe_child(show_elyby.read().then(|| {
                elyby_dialog(
                    elyby_username,
                    elyby_password,
                    elyby_two_factor,
                    mutation_error(&add_elyby),
                    add_elyby.read().state().is_loading(),
                    on_confirm_elyby,
                    show_elyby,
                )
            }))
            .maybe_child(msa.popup())
    }
}

fn account_preview(account: &MinecraftAccount) -> impl IntoElement {
    rect()
        .horizontal()
        .width(Size::fill())
        .spacing(24.)
        .child(
            rect()
                .horizontal()
                .spacing(12.)
                .cross_align(Alignment::Center)
                .child(
                    Avatar::new(account.id.to_string())
                        .width(Size::px(48.))
                        .height(Size::px(48.)),
                )
                .child(
                    rect()
                        .vertical()
                        .spacing(4.)
                        .child(
                            label()
                                .text(account.username.clone())
                                .font_size(text_size(16.))
                                .font_weight(FontWeight::SEMI_BOLD)
                                .color(colors::fg_primary()),
                        )
                        .child(
                            label()
                                .text(account.id.to_string())
                                .font_size(text_size(12.))
                                .color(colors::fg_secondary()),
                        ),
                ),
        )
        .into_element()
}

fn mutation_error<M>(mutation: &freya::query::UseMutation<M>) -> Option<String>
where
    M: freya::query::MutationCapability,
    M::Err: std::fmt::Display,
{
    match &*mutation.read().state() {
        MutationStateData::Settled { res: Err(err), .. } => Some(err.to_string()),
        MutationStateData::Loading { res: Some(Err(err)) } => Some(err.to_string()),
        _ => None,
    }
}

fn sign_in_card(
    elyby_pending: bool,
    microsoft_pending: bool,
    elyby_error: Option<String>,
    microsoft_error: Option<String>,
    on_elyby: impl FnMut(Event<PressEventData>) + 'static,
    on_microsoft: impl FnMut(Event<PressEventData>) + 'static,
) -> impl IntoElement {
    rect()
        .vertical()
        .spacing(12.)
        .cross_align(Alignment::Start)
        .child(
            Button::new()
                .primary()
                .large()
                .enabled(!elyby_pending)
                .on_press(on_elyby)
                .child(Icon::new(IconType::Globe01).size(16.))
                .text(if elyby_pending { "Signing in…" } else { "Add Ely.by" }),
        )
        .child(
            Button::new()
                .secondary()
                .large()
                .enabled(!microsoft_pending)
                .on_press(on_microsoft)
                .child(Icon::new(IconType::Globe01).size(16.))
                .text(if microsoft_pending {
                    t("oneclient.onboarding.account.signing_in")
                } else {
                    "Add Microsoft"
                }),
        )
        .maybe_child(elyby_error.map(|message| {
            rect()
                .horizontal()
                .cross_align(Alignment::Center)
                .spacing(6.)
                .child(
                    Icon::new(IconType::AlertTriangle)
                        .size(13.)
                        .color(colors::danger()),
                )
                .child(
                    label()
                        .text(message)
                        .font_size(text_size(12.))
                        .color(colors::danger()),
                )
                .into_element()
        }))
        .maybe_child(microsoft_error.map(|message| {
            rect()
                .horizontal()
                .cross_align(Alignment::Center)
                .spacing(6.)
                .child(
                    Icon::new(IconType::AlertTriangle)
                        .size(13.)
                        .color(colors::danger()),
                )
                .child(
                    label()
                        .text(message)
                        .font_size(text_size(12.))
                        .color(colors::danger()),
                )
                .into_element()
        }))
        .into_element()
}

fn elyby_dialog(
    username: State<String>,
    mut password: State<String>,
    mut two_factor: State<String>,
    error: Option<String>,
    pending: bool,
    on_confirm: impl FnMut(Event<PressEventData>) + 'static,
    mut show_elyby: State<bool>,
) -> impl IntoElement {
    OverlayPopup::new()
        .on_close(move |()| {
            show_elyby.set(false);
            password.set(String::new());
            two_factor.set(String::new());
        })
        .child(
            rect()
                .width(Size::window_percent(100.))
                .height(Size::window_percent(100.))
                .center()
                .child(
                    rect()
                        .vertical()
                        .width(Size::px(380.))
                        .max_width(Size::window_percent(90.))
                        .spacing(16.)
                        .padding(Gaps::new_all(20.))
                        .corner_radius(rounded(16.))
                        .background(colors::page_elevated())
                        .border(border_all_color(1., colors::component_border()))
                        .child(
                            label()
                                .text("Sign in with Ely.by")
                                .font_size(text_size(18.))
                                .font_weight(FontWeight::SEMI_BOLD)
                                .color(colors::fg_primary()),
                        )
                        .child(
                            label()
                                .text("Your password is sent to Ely.by over HTTPS and is not saved by the launcher.")
                                .font_size(text_size(12.))
                                .color(colors::fg_secondary()),
                        )
                        .child(
                            rect()
                                .vertical()
                                .width(Size::fill())
                                .spacing(6.)
                                .child(label().text("Ely.by username or email").font_size(text_size(11.)).color(colors::fg_secondary()))
                                .child(TextInput::new(username).placeholder("Username or email")),
                        )
                        .child(
                            rect()
                                .vertical()
                                .width(Size::fill())
                                .spacing(6.)
                                .child(label().text("Password").font_size(text_size(11.)).color(colors::fg_secondary()))
                                .child(TextInput::new(password).mode(InputMode::new_password()).placeholder("Password")),
                        )
                        .child(
                            rect()
                                .vertical()
                                .width(Size::fill())
                                .spacing(6.)
                                .child(label().text("Two-factor code (optional)").font_size(text_size(11.)).color(colors::fg_secondary()))
                                .child(TextInput::new(two_factor).placeholder("Authenticator code")),
                        )
                        .maybe_child(error.map(|message| {
                            label().text(message).font_size(text_size(12.)).color(colors::danger()).into_element()
                        }))
                        .child(
                            rect()
                                .horizontal()
                                .width(Size::fill())
                                .main_align(Alignment::End)
                                .spacing(8.)
                                .child(
                                    Button::new()
                                        .ghost()
                                        .on_press(move |_| {
                                            show_elyby.set(false);
                                            password.set(String::new());
                                            two_factor.set(String::new());
                                        })
                                        .text(t("oneclient.common.cancel")),
                                )
                                .child(
                                    Button::new()
                                        .primary()
                                        .enabled(!pending)
                                        .on_press(on_confirm)
                                        .text(if pending { "Signing in…" } else { "Sign in" }),
                                ),
                        ),
                ),
        )
        .into_element()
}
