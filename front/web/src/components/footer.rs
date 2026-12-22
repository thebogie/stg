use crate::api::version::{get_version_info, VersionInfo};
use crate::auth::AuthContext;
use crate::Route;
use yew::prelude::*;
use yew_router::prelude::*;

#[function_component(Footer)]
pub fn footer() -> Html {
    let auth = use_context::<AuthContext>().expect("Auth context not found");
    let signed_in = auth.state.player.is_some();
    let version_info = use_state(|| None::<VersionInfo>);
    let error = use_state(|| None::<String>);

    {
        let version_info = version_info.clone();
        let error = error.clone();
        use_effect_with((), move |_| {
            wasm_bindgen_futures::spawn_local(async move {
                match get_version_info().await {
                    Ok(info) => {
                        version_info.set(Some(info));
                        error.set(None);
                    }
                    Err(e) => {
                        error.set(Some(e));
                    }
                }
            });
        });
    }

    html! {
        <footer class="bg-felt-dark text-paper mt-auto">
            <div class="max-w-7xl mx-auto px-4 sm:px-6 lg:px-8 py-8">
                <div class="grid grid-cols-1 md:grid-cols-3 gap-8">
                    <div class="text-center md:text-left">
                        <div class="font-serif text-2xl font-bold tracking-tight mb-3">{"STG"}</div>
                        <p class="text-paper/80 text-sm leading-relaxed max-w-md mx-auto md:mx-0">
                            {"Smack Talk Gaming. A club contest log for recording games after play, browsing history, and following ratings."}
                        </p>
                    </div>

                    <div class="text-center md:text-left">
                        <h3 class="font-serif text-lg font-semibold mb-3">{"Club"}</h3>
                        <ul class="space-y-2 text-sm">
                            <li><Link<Route> to={Route::Home} classes="text-paper/80 hover:text-paper">{"Home"}</Link<Route>></li>
                            if signed_in {
                                <li><Link<Route> to={Route::Contests} classes="text-paper/80 hover:text-paper">{"Contests"}</Link<Route>></li>
                                <li><Link<Route> to={Route::Venues} classes="text-paper/80 hover:text-paper">{"Venues"}</Link<Route>></li>
                                <li><Link<Route> to={Route::Games} classes="text-paper/80 hover:text-paper">{"Games"}</Link<Route>></li>
                                <li><Link<Route> to={Route::Players} classes="text-paper/80 hover:text-paper">{"Players"}</Link<Route>></li>
                            }
                            <li><Link<Route> to={Route::Leaderboards} classes="text-paper/80 hover:text-paper">{"Leaderboards"}</Link<Route>></li>
                            <li><Link<Route> to={Route::Help} classes="text-paper/80 hover:text-paper">{"Help"}</Link<Route>></li>
                        </ul>
                    </div>

                    <div class="text-center md:text-left">
                        <h3 class="font-serif text-lg font-semibold mb-3">{"Account"}</h3>
                        <ul class="space-y-2 text-sm">
                            if signed_in {
                                <li><Link<Route> to={Route::Profile} classes="text-paper/80 hover:text-paper">{"Profile"}</Link<Route>></li>
                                <li><Link<Route> to={Route::Contest} classes="text-paper/80 hover:text-paper">{"Record contest"}</Link<Route>></li>
                            } else {
                                <li><Link<Route> to={Route::Login} classes="text-paper/80 hover:text-paper">{"Log in"}</Link<Route>></li>
                            }
                        </ul>
                    </div>
                </div>

                <div class="border-t border-paper/15 mt-8 pt-6">
                    <div class="flex flex-col sm:flex-row justify-between items-center gap-4">
                        <div class="text-center sm:text-left">
                            <p class="text-paper/80 text-sm">
                                {format!("© {} STG. All rights reserved.", chrono::Utc::now().format("%Y"))}
                            </p>
                            <div class="mt-2 text-xs text-paper/60 font-mono">
                                if let Some(ref info) = *version_info {
                                    if !crate::version::Version::build_version().is_empty() {
                                        <div class="font-semibold text-paper/80">{"Version: "}{crate::version::Version::build_version()}</div>
                                    }
                                    <div>{"Frontend: v"}{crate::version::Version::current()}</div>
                                    <div>{"Backend: v"}{&info.version}</div>
                                    if let Some(ref build_date) = info.build_date {
                                        <div>{"Build: "}{build_date}</div>
                                    }
                                    if let Some(ref frontend_tag) = info.frontend_image_tag {
                                        if frontend_tag != "latest" {
                                            <div>{"Frontend Tag: "}{frontend_tag}</div>
                                        }
                                    }
                                    if let Some(ref backend_tag) = info.backend_image_tag {
                                        if backend_tag != "latest" {
                                            <div>{"Backend Tag: "}{backend_tag}</div>
                                        }
                                    }
                                    if let Some(ref git_commit) = info.git_commit {
                                        <div>{"Commit: "}{git_commit}</div>
                                    }
                                } else if error.is_some() {
                                    if !crate::version::Version::build_version().is_empty() {
                                        <div class="font-semibold text-paper/80">{"Version: "}{crate::version::Version::build_version()}</div>
                                    }
                                    <div>{"Frontend: v"}{crate::version::Version::current()}</div>
                                    <div>{"Backend version unavailable"}</div>
                                } else {
                                    <div>{"Loading version..."}</div>
                                }
                            </div>
                        </div>
                    </div>
                </div>
            </div>
        </footer>
    }
}
