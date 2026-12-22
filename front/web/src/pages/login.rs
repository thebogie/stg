use log::debug;
use web_sys::HtmlInputElement;
use yew::events::{InputEvent, SubmitEvent};
use yew::prelude::*;
use yew_router::prelude::*;

use crate::auth::AuthContext;
use crate::Route;

#[function_component(Login)]
pub fn login() -> Html {
    let email = use_state(String::new);
    let password = use_state(String::new);
    let error = use_state(String::new);
    let loading = use_state(|| false);

    let auth = use_context::<AuthContext>().expect("Auth context not found");
    let navigator = use_navigator().unwrap();

    {
        let navigator = navigator.clone();
        let auth_state = auth.state.clone();
        use_effect_with((), move |_| {
            if auth_state.player.is_some() {
                debug!("User already authenticated, redirecting to profile");
                navigator.push(&Route::Profile);
            }
            || ()
        });
    }

    let onsubmit = {
        let email = email.clone();
        let password = password.clone();
        let error = error.clone();
        let loading = loading.clone();
        let auth = auth.clone();

        Callback::from(move |e: SubmitEvent| {
            e.prevent_default();
            let email = email.to_string();
            let password = password.to_string();

            if email.is_empty() || password.is_empty() {
                error.set("Please enter both email and password".to_string());
                return;
            }

            loading.set(true);
            error.set(String::new());
            auth.login.emit((email, password));
        })
    };

    let onemailinput = {
        let email = email.clone();
        Callback::from(move |e: InputEvent| {
            let input: HtmlInputElement = e.target_unchecked_into();
            email.set(input.value());
        })
    };

    let onpasswordinput = {
        let password = password.clone();
        Callback::from(move |e: InputEvent| {
            let input: HtmlInputElement = e.target_unchecked_into();
            password.set(input.value());
        })
    };

    {
        let loading = loading.clone();
        let error = error.clone();
        let auth_state = auth.state.clone();
        use_effect_with(auth_state, move |state| {
            loading.set(state.loading);
            if let Some(err) = &state.error {
                error.set(err.clone());
            }
            || ()
        });
    }

    {
        let auth_state = auth.state.clone();
        let navigator = navigator.clone();
        use_effect_with(auth_state.player.clone(), move |player| {
            if player.is_some() {
                debug!("Login successful, redirecting to profile");
                navigator.push(&Route::Profile);
            }
            || ()
        });
    }

    html! {
        <div class="stg-page flex items-center justify-center py-12 px-4 sm:px-6 lg:px-8">
            <div class="stg-card max-w-md w-full p-6 sm:p-8">
                <p class="text-center font-serif text-sm font-semibold tracking-wide text-felt mb-2">{"Smack Talk Gaming"}</p>
                <h1 class="text-center font-serif text-3xl font-bold text-ink mb-2">
                    {"Log in"}
                </h1>
                <p class="text-center text-sm text-muted mb-6">
                    {"Use the email and password for your club account."}
                </p>
                <form class="space-y-4" onsubmit={onsubmit}>
                    <div>
                        <label for="email" class="block text-sm font-medium text-ink mb-1">{"Email"}</label>
                        <input
                            id="email"
                            name="email"
                            type="email"
                            required=true
                            class="block w-full px-3 py-2 border border-[#e4d9c5] rounded-md bg-paper text-ink placeholder-muted focus:outline-none focus:ring-2 focus:ring-felt focus:border-felt"
                            placeholder="Email address"
                            oninput={onemailinput}
                        />
                    </div>
                    <div>
                        <label for="password" class="block text-sm font-medium text-ink mb-1">{"Password"}</label>
                        <input
                            id="password"
                            name="password"
                            type="password"
                            required=true
                            class="block w-full px-3 py-2 border border-[#e4d9c5] rounded-md bg-paper text-ink placeholder-muted focus:outline-none focus:ring-2 focus:ring-felt focus:border-felt"
                            placeholder="Password"
                            oninput={onpasswordinput}
                        />
                    </div>

                    if !error.is_empty() {
                        <div class="text-red-700 text-sm text-center">
                            {error.to_string()}
                        </div>
                    }

                    <button
                        type="submit"
                        disabled={*loading}
                        class="stg-btn w-full disabled:opacity-50"
                    >
                        if *loading {
                            {"Signing in..."}
                        } else {
                            {"Log in"}
                        }
                    </button>
                </form>
            </div>
        </div>
    }
}
