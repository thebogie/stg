use crate::auth::AuthContext;
use crate::components::auth::login_modal::LoginModal;
use crate::tauri::is_tauri;
use crate::Route;
use shared::dto::player::PlayerDto;

fn player_nav_label(player: &PlayerDto) -> String {
    let handle = player.handle.trim();
    if handle.is_empty() {
        player.email.clone()
    } else {
        handle.to_string()
    }
}
use gloo::events::EventListener;
use gloo_utils::window;
use wasm_bindgen::JsCast;
use yew::prelude::*;
use yew_router::prelude::*;

fn desktop_link_class(active: bool) -> Classes {
    classes!(
        "px-2.5",
        "py-2",
        "rounded-md",
        "text-sm",
        "font-medium",
        "transition-colors",
        "duration-200",
        "min-h-[44px]",
        "flex",
        "items-center",
        "whitespace-nowrap",
        if active {
            classes!("bg-white/15", "text-paper")
        } else {
            classes!("text-paper/85", "hover:bg-white/10", "hover:text-paper")
        }
    )
}

fn mobile_item_class() -> Classes {
    classes!(
        "w-full",
        "flex",
        "items-center",
        "px-3",
        "py-3",
        "text-left",
        "text-base",
        "font-semibold",
        "text-paper",
        "rounded-xl",
        "bg-white/10",
        "hover:bg-white/15",
        "active:bg-white/20",
        "transition"
    )
}

#[function_component(Nav)]
pub fn nav() -> Html {
    let auth = use_context::<AuthContext>().expect("Auth context not found");
    let show_login_modal = use_state(|| false);
    let navigator = use_navigator().unwrap();
    let current_route = use_route::<Route>().unwrap_or(Route::Home);
    let is_palette_open = use_state(|| false);
    let in_tauri = is_tauri();

    let do_login = {
        let show_login_modal = show_login_modal.clone();
        Callback::from(move |_: ()| {
            show_login_modal.set(true);
        })
    };

    let do_logout = {
        let auth = auth.clone();
        let navigator = navigator.clone();
        Callback::from(move |_: ()| {
            auth.logout.emit(());
            navigator.push(&Route::Home);
        })
    };

    let on_modal_close = {
        let show_login_modal = show_login_modal.clone();
        Callback::from(move |_: MouseEvent| {
            show_login_modal.set(false);
        })
    };

    let toggle_mobile_menu = {
        let is_palette_open = is_palette_open.clone();
        Callback::from(move |e: MouseEvent| {
            e.stop_propagation();
            is_palette_open.set(!*is_palette_open);
        })
    };

    let do_record_contest = {
        let navigator = navigator.clone();
        let is_palette_open = is_palette_open.clone();
        Callback::from(move |_: ()| {
            navigator.push(&Route::Contest);
            is_palette_open.set(false);
        })
    };

    let do_start_contest = {
        let navigator = navigator.clone();
        let is_palette_open = is_palette_open.clone();
        Callback::from(move |_: ()| {
            navigator.push(&Route::TrackerStart);
            is_palette_open.set(false);
        })
    };

    let close_palette = {
        let is_palette_open = is_palette_open.clone();
        Callback::from(move |_: MouseEvent| {
            is_palette_open.set(false);
        })
    };

    let close_palette_unit = {
        let is_palette_open = is_palette_open.clone();
        Callback::from(move |_: ()| {
            is_palette_open.set(false);
        })
    };

    let go_to_route = {
        let navigator = navigator.clone();
        let close_palette_unit = close_palette_unit.clone();
        Callback::from(move |route: Route| {
            navigator.push(&route);
            close_palette_unit.emit(());
        })
    };

    {
        let is_palette_open = is_palette_open.clone();
        use_effect_with(is_palette_open.clone(), move |open| {
            if !**open {
                return Box::new(|| {}) as Box<dyn FnOnce()>;
            }

            let is_palette_open = is_palette_open.clone();
            let listener =
                EventListener::new(&window(), "keydown", move |event: &web_sys::Event| {
                    if let Some(e) = event.dyn_ref::<web_sys::KeyboardEvent>() {
                        if e.key() == "Escape" {
                            is_palette_open.set(false);
                        }
                    }
                });

            Box::new(move || drop(listener)) as Box<dyn FnOnce()>
        });
    }

    html! {
        <>
            <nav class="sticky top-0 z-50 bg-felt-dark text-paper shadow-md">
                <div class="max-w-7xl mx-auto px-4 sm:px-6 lg:px-8">
                    <div class="flex justify-between h-16 items-center gap-3">
                        <div class="flex items-center gap-3 min-w-0">
                            <Link<Route> to={Route::Home} classes="flex items-center shrink-0">
                                <span class="font-serif text-lg font-bold tracking-wide bg-paper text-felt-dark px-2 py-0.5 rounded">{"STG"}</span>
                            </Link<Route>>

                            <div class="hidden lg:flex items-center gap-1">
                                <Link<Route>
                                    to={Route::Home}
                                    classes={desktop_link_class(current_route == Route::Home)}
                                >
                                    {"Home"}
                                </Link<Route>>
                                if auth.state.player.is_some() {
                                    <Link<Route>
                                        to={Route::Contests}
                                        classes={desktop_link_class(matches!(current_route, Route::Contests | Route::ContestsWithGame { .. }))}
                                    >
                                        {"Contests"}
                                    </Link<Route>>
                                    <Link<Route>
                                        to={Route::Games}
                                        classes={desktop_link_class(current_route == Route::Games)}
                                    >
                                        {"Games"}
                                    </Link<Route>>
                                    <Link<Route>
                                        to={Route::Players}
                                        classes={desktop_link_class(current_route == Route::Players)}
                                    >
                                        {"Players"}
                                    </Link<Route>>
                                    <Link<Route>
                                        to={Route::Venues}
                                        classes={desktop_link_class(current_route == Route::Venues)}
                                    >
                                        {"Venues"}
                                    </Link<Route>>
                                }
                                <Link<Route>
                                    to={Route::Leaderboards}
                                    classes={desktop_link_class(current_route == Route::Leaderboards)}
                                >
                                    {"Leaderboards"}
                                </Link<Route>>
                                if auth.state.player.is_some() {
                                    <Link<Route>
                                        to={Route::Analytics}
                                        classes={desktop_link_class(current_route == Route::Analytics)}
                                    >
                                        {"Statistics"}
                                    </Link<Route>>
                                }
                                <Link<Route>
                                    to={Route::Help}
                                    classes={desktop_link_class(current_route == Route::Help)}
                                >
                                    {"Help"}
                                </Link<Route>>
                            </div>
                        </div>

                        <div class="flex items-center gap-2 shrink-0">
                            if let Some(player) = &auth.state.player {
                                <div class="hidden lg:flex items-center gap-2">
                                    <Link<Route>
                                        to={Route::Profile}
                                        classes={desktop_link_class(current_route == Route::Profile)}
                                    >
                                        {player_nav_label(player)}
                                    </Link<Route>>
                                    if auth.state.is_admin() {
                                        <Link<Route>
                                            to={Route::Admin}
                                            classes={classes!(
                                                "px-2", "py-1", "text-xs", "font-semibold", "rounded-full",
                                                "bg-brass", "text-felt-dark", "min-h-[32px]", "flex", "items-center"
                                            )}
                                        >
                                            {"Admin"}
                                        </Link<Route>>
                                    }
                                    if in_tauri {
                                        <button
                                            onclick={do_start_contest.clone().reform(|_| ())}
                                            class="inline-flex items-center justify-center px-3 py-2 rounded-md text-sm font-medium text-paper border border-paper/30 hover:bg-white/10 min-h-[36px]"
                                            aria-label="Start contest"
                                            title="Start contest (live tracker)"
                                        >
                                            {"Start"}
                                        </button>
                                    }
                                    <button
                                        onclick={do_record_contest.clone().reform(|_| ())}
                                        class="inline-flex items-center justify-center px-3 py-2 rounded-md text-sm font-semibold text-felt-dark bg-paper hover:bg-card min-h-[36px]"
                                        aria-label="Record contest"
                                        title="Record contest after play"
                                    >
                                        {"Record"}
                                    </button>
                                    <button
                                        onclick={do_logout.clone().reform(|_| ())}
                                        class="inline-flex items-center px-3 py-1.5 text-xs font-medium rounded-md text-paper/80 hover:text-paper hover:bg-white/10 min-h-[32px]"
                                    >
                                        {"Logout"}
                                    </button>
                                </div>
                            } else {
                                <button
                                    onclick={do_login.clone().reform(|_| ())}
                                    class="inline-flex items-center px-3 sm:px-4 py-2 text-sm font-semibold rounded-md text-felt-dark bg-paper hover:bg-card min-h-[44px]"
                                >
                                    {"Log in"}
                                </button>
                            }

                            <button
                                onclick={toggle_mobile_menu}
                                class="lg:hidden inline-flex items-center justify-center p-3 rounded-md text-paper hover:bg-white/10 focus:outline-none focus:ring-2 focus:ring-inset focus:ring-paper min-h-[44px] min-w-[44px]"
                                aria-label="Open menu"
                                aria-expanded={(*is_palette_open).to_string()}
                            >
                                <div class={classes!(
                                    "w-6", "h-6", "flex", "flex-col", "justify-center", "items-center",
                                    if *is_palette_open { classes!("space-y-0") } else { classes!("space-y-1.5") }
                                )}>
                                    <span class={classes!(
                                        "block", "w-6", "h-0.5", "bg-paper", "transform",
                                        "transition-all", "duration-300", "origin-center",
                                        if *is_palette_open { classes!("rotate-45", "translate-y-0.5") } else { classes!() }
                                    )}></span>
                                    <span class={classes!(
                                        "block", "w-6", "h-0.5", "bg-paper", "transition-all", "duration-300",
                                        if *is_palette_open { classes!("opacity-0") } else { classes!() }
                                    )}></span>
                                    <span class={classes!(
                                        "block", "w-6", "h-0.5", "bg-paper", "transform",
                                        "transition-all", "duration-300", "origin-center",
                                        if *is_palette_open { classes!("-rotate-45", "-translate-y-0.5") } else { classes!() }
                                    )}></span>
                                </div>
                            </button>
                        </div>
                    </div>
                </div>
            </nav>

            {if *is_palette_open {
                html! {
                <div class="lg:hidden fixed inset-0 z-[60]">
                    <div class="absolute inset-0" onclick={close_palette.clone()} />
                    <div
                        class="absolute top-16 right-4 w-[min(18rem,calc(100vw-2rem))] rounded-2xl border border-paper/15 bg-felt-dark shadow-2xl overflow-hidden"
                        role="dialog"
                        aria-label="Menu"
                    >
                    <div class="px-4 py-3 border-b border-paper/10 flex items-center justify-between gap-3">
                        <div class="min-w-0">
                            <div class="text-paper text-sm font-semibold">{"Menu"}</div>
                            if let Some(player) = &auth.state.player {
                                <div class="text-paper/60 text-xs truncate">{player_nav_label(player)}</div>
                            }
                        </div>
                        <button
                            class="inline-flex items-center justify-center rounded-xl p-2 text-paper/70 hover:text-paper hover:bg-white/10"
                            onclick={close_palette.clone()}
                            aria-label="Close menu"
                        >
                            {"Close"}
                        </button>
                    </div>

                    <div class="py-2 px-2 space-y-1">
                        <button type="button" onclick={go_to_route.clone().reform(|_| Route::Home)} class={mobile_item_class()}>
                            {"Home"}
                        </button>
                        <button type="button" onclick={go_to_route.clone().reform(|_| Route::Leaderboards)} class={mobile_item_class()}>
                            {"Leaderboards"}
                        </button>
                        <button type="button" onclick={go_to_route.clone().reform(|_| Route::Help)} class={mobile_item_class()}>
                            {"Help"}
                        </button>

                        if auth.state.player.is_some() {
                            <button type="button" onclick={go_to_route.clone().reform(|_| Route::Contests)} class={mobile_item_class()}>
                                {"Contests"}
                            </button>
                            <button type="button" onclick={go_to_route.clone().reform(|_| Route::Games)} class={mobile_item_class()}>
                                {"Games"}
                            </button>
                            <button type="button" onclick={go_to_route.clone().reform(|_| Route::Players)} class={mobile_item_class()}>
                                {"Players"}
                            </button>
                            <button type="button" onclick={go_to_route.clone().reform(|_| Route::Venues)} class={mobile_item_class()}>
                                {"Venues"}
                            </button>
                            <button type="button" onclick={go_to_route.clone().reform(|_| Route::Analytics)} class={mobile_item_class()}>
                                {"Statistics"}
                            </button>
                            <button type="button" onclick={go_to_route.clone().reform(|_| Route::Profile)} class={mobile_item_class()}>
                                {"Profile"}
                            </button>
                            if auth.state.is_admin() {
                                <button type="button" onclick={go_to_route.clone().reform(|_| Route::Admin)} class={mobile_item_class()}>
                                    {"Admin"}
                                </button>
                            }

                            <div class="px-2 pt-3 pb-2 border-t border-paper/10 space-y-2">
                                if in_tauri {
                                    <button
                                        onclick={do_start_contest.clone().reform(|_| ())}
                                        class="w-full inline-flex items-center justify-center px-4 py-2.5 rounded-xl text-sm font-semibold text-paper border border-paper/30 hover:bg-white/10"
                                    >
                                        {"Start contest"}
                                    </button>
                                }
                                <button
                                    onclick={do_record_contest.clone().reform(|_| ())}
                                    class="w-full inline-flex items-center justify-center px-4 py-2.5 rounded-xl text-sm font-semibold text-felt-dark bg-paper hover:bg-card"
                                >
                                    {"Record contest"}
                                </button>
                                <button
                                    onclick={{
                                        let close_palette_unit = close_palette_unit.clone();
                                        let do_logout = do_logout.clone();
                                        Callback::from(move |_| {
                                            close_palette_unit.emit(());
                                            do_logout.emit(());
                                        })
                                    }}
                                    class="w-full inline-flex items-center justify-center px-4 py-2.5 rounded-xl text-sm font-semibold text-paper bg-white/10 hover:bg-white/15"
                                >
                                    {"Logout"}
                                </button>
                            </div>
                        } else {
                            <div class="px-2 pt-3 pb-2 border-t border-paper/10">
                                <button
                                    onclick={{
                                        let close_palette_unit = close_palette_unit.clone();
                                        let do_login = do_login.clone();
                                        Callback::from(move |_| {
                                            close_palette_unit.emit(());
                                            do_login.emit(());
                                        })
                                    }}
                                    class="w-full inline-flex items-center justify-center px-4 py-2.5 rounded-xl text-sm font-semibold text-felt-dark bg-paper"
                                >
                                    {"Log in"}
                                </button>
                            </div>
                        }
                    </div>
                </div>
                </div>
                }
            } else {
                html! {}
            }}

            <LoginModal
                show={*show_login_modal}
                on_close={on_modal_close}
            />
        </>
    }
}
