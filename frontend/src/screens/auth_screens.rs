use leptos::prelude::*;
use leptos::task::spawn_local;
use voices_shared::{LoginRequest, RegisterRequest};

use crate::api;
use crate::state::{AppStore, AuthScreen};
use crate::voice_bridge;

#[component]
fn EyeIcon(visible: bool) -> impl IntoView {
    if visible {
        view! {
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                <path d="M17.94 17.94A10.07 10.07 0 0 1 12 20c-7 0-11-8-11-8a18.45 18.45 0 0 1 5.06-5.94"/>
                <path d="M9.9 4.24A9.12 9.12 0 0 1 12 4c7 0 11 8 11 8a18.5 18.5 0 0 1-2.16 3.19"/>
                <line x1="1" y1="1" x2="23" y2="23"/>
            </svg>
        }.into_any()
    } else {
        view! {
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                <path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/>
                <circle cx="12" cy="12" r="3"/>
            </svg>
        }.into_any()
    }
}

#[component]
pub fn AuthScreens(store: AppStore, on_authenticated: impl Fn() + Copy + Send + Sync + 'static) -> impl IntoView {
    view! {
        <div class="auth-shell">
            {move || match store.auth_screen.get() {
                AuthScreen::Welcome => view! { <WelcomeView store=store /> }.into_any(),
                AuthScreen::Login => view! { <LoginView store=store on_authenticated=on_authenticated /> }.into_any(),
                AuthScreen::Register => view! { <RegisterView store=store on_authenticated=on_authenticated /> }.into_any(),
            }}
        </div>
    }
}

#[component]
fn WelcomeView(store: AppStore) -> impl IntoView {
    view! {
        <div class="auth-card">
            <div class="brand-mark">
                <div class="brand-dot">"V"</div>
                <span>"Voices"</span>
            </div>
            <h1 class="auth-title">"Minimalist gerçek zamanlı iletişim"</h1>
            <p class="auth-sub">
                "Özel mesajlaşma, gruplar, metin ve ses kanalları ile dosya paylaşımı — Rust ve açık kaynaklı altyapı ile güçlendirilmiştir."
            </p>
            <div style="display:flex; flex-direction:column; gap:10px;">
                <button class="btn btn-primary" on:click=move |_| store.auth_screen.set(AuthScreen::Login)>
                    "Giriş Yap"
                </button>
                <button class="btn btn-surface" on:click=move |_| store.auth_screen.set(AuthScreen::Register)>
                    "Hesap Oluştur"
                </button>
            </div>
        </div>
    }
}

#[component]
fn LoginView(store: AppStore, on_authenticated: impl Fn() + Copy + Send + Sync + 'static) -> impl IntoView {
    let identifier = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let error = RwSignal::new(Option::<String>::None);
    let loading = RwSignal::new(false);
    let google_loading = RwSignal::new(false);
    let show_password = RwSignal::new(false);

    let start_google = move |_| {
        if google_loading.get() {
            return;
        }
        google_loading.set(true);
        error.set(None);
        spawn_local(async move {
            match api::get_google_auth_url().await {
                Ok(res) => {
                    voice_bridge::openExternal(&res.url);
                    for _ in 0..80 {
                        gloo_timers::future::TimeoutFuture::new(1500).await;
                        match api::poll_google_auth(&res.state).await {
                            Ok(Some(auth)) => {
                                store.current_user.set(Some(auth.user));
                                on_authenticated();
                                google_loading.set(false);
                                return;
                            }
                            Ok(None) => continue,
                            Err(e) => {
                                error.set(Some(e));
                                google_loading.set(false);
                                return;
                            }
                        }
                    }
                    error.set(Some("Google giriş zaman aşımına uğradı.".into()));
                }
                Err(e) => {
                    if e.contains("404") {
                        error.set(Some("Google ile giriş şu anda sunucuda aktif değil (404). Sunucunun güncel sürümle yeniden dağıtılması gerekiyor.".into()));
                    } else {
                        error.set(Some(e));
                    }
                }
            }
            google_loading.set(false);
        });
    };

    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if loading.get() {
            return;
        }
        loading.set(true);
        error.set(None);
        let req = LoginRequest {
            identifier: identifier.get(),
            password: password.get(),
            device_name: Some("Voices Desktop".into()),
        };
        spawn_local(async move {
            match api::login(req).await {
                Ok(res) => {
                    store.current_user.set(Some(res.user));
                    on_authenticated();
                }
                Err(e) => error.set(Some(e)),
            }
            loading.set(false);
        });
    };

    view! {
        <form class="auth-card" on:submit=submit>
            <div class="brand-mark">
                <div class="brand-dot">"V"</div>
                <span>"Voices"</span>
            </div>
            <h1 class="auth-title">"Tekrar hoş geldin"</h1>
            <p class="auth-sub">"Kullanıcı adın veya e-posta adresin ile giriş yap."</p>

            {move || error.get().map(|e| view! { <div class="error-banner">{e}</div> })}

            <div class="form-field">
                <label class="form-label">"Kullanıcı Adı veya E-posta"</label>
                <input
                    class="input"
                    type="text"
                    required=true
                    prop:value=move || identifier.get()
                    on:input=move |ev| identifier.set(event_target_value(&ev))
                />
            </div>
            <div class="form-field">
                <label class="form-label">"Şifre"</label>
                <div class="password-wrap">
                    <input
                        class="input"
                        type=move || if show_password.get() { "text" } else { "password" }
                        required=true
                        prop:value=move || password.get()
                        on:input=move |ev| password.set(event_target_value(&ev))
                    />
                    <button
                        type="button"
                        class="password-toggle"
                        title=move || if show_password.get() { "Şifreyi Gizle" } else { "Şifreyi Göster" }
                        on:click=move |_| show_password.update(|v| *v = !*v)
                    >
                        {move || view! { <EyeIcon visible=show_password.get() /> }}
                    </button>
                </div>
            </div>
            <button class="btn btn-primary" style="width:100%;" type="submit" disabled=move || loading.get()>
                {move || if loading.get() { "Giriş yapılıyor..." } else { "Giriş Yap" }}
            </button>
            <button
                type="button"
                class="btn btn-surface"
                style="width:100%; margin-top:8px;"
                disabled=move || google_loading.get()
                on:click=start_google
            >
                {move || if google_loading.get() { "Google bekleniyor..." } else { "Google ile Giriş Yap" }}
            </button>
            <div style="margin-top:14px; display:flex; justify-content:space-between; font-size:13px; color:var(--text-secondary);">
                <button type="button" on:click=move |_| store.auth_screen.set(AuthScreen::Welcome)>"Geri"</button>
                <button type="button" style="color:var(--accent);" on:click=move |_| store.auth_screen.set(AuthScreen::Register)>"Hesabın yok mu?"</button>
            </div>
        </form>
    }
}

#[component]
fn RegisterView(store: AppStore, on_authenticated: impl Fn() + Copy + Send + Sync + 'static) -> impl IntoView {
    let username = RwSignal::new(String::new());
    let email = RwSignal::new(String::new());
    let display_name = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let password_confirm = RwSignal::new(String::new());
    let availability = RwSignal::new(Option::<bool>::None);
    let error = RwSignal::new(Option::<String>::None);
    let loading = RwSignal::new(false);
    let show_password = RwSignal::new(false);
    let show_confirm = RwSignal::new(false);

    let check_avail = move |_| {
        let u = username.get();
        if u.trim().len() < 3 {
            availability.set(None);
            return;
        }
        spawn_local(async move {
            if let Ok(res) = api::check_username(&u).await {
                availability.set(Some(res.available));
            }
        });
    };

    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if loading.get() {
            return;
        }
        loading.set(true);
        error.set(None);
        let dn = display_name.get();
        let req = RegisterRequest {
            username: username.get(),
            email: email.get(),
            password: password.get(),
            password_confirm: password_confirm.get(),
            display_name: if dn.trim().is_empty() { None } else { Some(dn) },
        };
        spawn_local(async move {
            match api::register(req).await {
                Ok(res) => {
                    store.current_user.set(Some(res.user));
                    on_authenticated();
                }
                Err(e) => error.set(Some(e)),
            }
            loading.set(false);
        });
    };

    view! {
        <form class="auth-card" on:submit=submit>
            <div class="brand-mark">
                <div class="brand-dot">"V"</div>
                <span>"Voices"</span>
            </div>
            <h1 class="auth-title">"Hesabını oluştur"</h1>
            <p class="auth-sub">"Arkadaşlarınla bağlantı kurmak için benzersiz bir kullanıcı adı seç."</p>

            {move || error.get().map(|e| view! { <div class="error-banner">{e}</div> })}

            <div class="form-field">
                <label class="form-label">
                    "Kullanıcı Adı "
                    {move || match availability.get() {
                        Some(true) => view! { <span style="color:var(--success);">"(Kullanılabilir)"</span> }.into_any(),
                        Some(false) => view! { <span style="color:var(--danger);">"(Kullanılamaz)"</span> }.into_any(),
                        None => view! { <span></span> }.into_any(),
                    }}
                </label>
                <input
                    class="input"
                    type="text"
                    required=true
                    prop:value=move || username.get()
                    on:input=move |ev| username.set(event_target_value(&ev))
                    on:blur=check_avail
                />
            </div>
            <div class="form-field">
                <label class="form-label">"Görünen Ad (isteğe bağlı, maks. 24 karakter)"</label>
                <input
                    class="input"
                    type="text"
                    maxlength="24"
                    prop:value=move || display_name.get()
                    on:input=move |ev| {
                        let val: String = event_target_value(&ev).chars().take(24).collect();
                        display_name.set(val);
                    }
                />
            </div>
            <div class="form-field">
                <label class="form-label">"E-posta"</label>
                <input
                    class="input"
                    type="email"
                    required=true
                    prop:value=move || email.get()
                    on:input=move |ev| email.set(event_target_value(&ev))
                />
            </div>
            <div class="form-field">
                <label class="form-label">"Şifre (en az 8 karakter, harf + rakam)"</label>
                <div class="password-wrap">
                    <input
                        class="input"
                        type=move || if show_password.get() { "text" } else { "password" }
                        required=true
                        prop:value=move || password.get()
                        on:input=move |ev| password.set(event_target_value(&ev))
                    />
                    <button
                        type="button"
                        class="password-toggle"
                        title=move || if show_password.get() { "Şifreyi Gizle" } else { "Şifreyi Göster" }
                        on:click=move |_| show_password.update(|v| *v = !*v)
                    >
                        {move || view! { <EyeIcon visible=show_password.get() /> }}
                    </button>
                </div>
            </div>
            <div class="form-field">
                <label class="form-label">"Şifre Tekrar"</label>
                <div class="password-wrap">
                    <input
                        class="input"
                        type=move || if show_confirm.get() { "text" } else { "password" }
                        required=true
                        prop:value=move || password_confirm.get()
                        on:input=move |ev| password_confirm.set(event_target_value(&ev))
                    />
                    <button
                        type="button"
                        class="password-toggle"
                        title=move || if show_confirm.get() { "Şifreyi Gizle" } else { "Şifreyi Göster" }
                        on:click=move |_| show_confirm.update(|v| *v = !*v)
                    >
                        {move || view! { <EyeIcon visible=show_confirm.get() /> }}
                    </button>
                </div>
            </div>
            <button class="btn btn-primary" style="width:100%;" type="submit" disabled=move || loading.get()>
                {move || if loading.get() { "Hesap oluşturuluyor..." } else { "Hesap Oluştur" }}
            </button>
            <div style="margin-top:14px; display:flex; justify-content:space-between; font-size:13px; color:var(--text-secondary);">
                <button type="button" on:click=move |_| store.auth_screen.set(AuthScreen::Welcome)>"Geri"</button>
                <button type="button" style="color:var(--accent);" on:click=move |_| store.auth_screen.set(AuthScreen::Login)>"Zaten hesabın var mı?"</button>
            </div>
        </form>
    }
}
