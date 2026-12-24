use crate::auth::{AuthContext, AuthProvider};
use crate::components::common::toast::{Toast, ToastContext, ToastProvider, ToastType};
use crate::components::config_loader::ConfigLoader;
use crate::components::footer::Footer;
use crate::components::nav::Nav;
use crate::context::profile_cache::ProfileCacheProvider;
use log::{debug, info};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsValue;
use yew::prelude::*;
use yew_router::prelude::*;

pub mod api;
pub mod auth;
pub mod components;
pub mod config;
pub mod context;
pub mod flatpickr;
pub mod hooks;
pub mod tauri;
pub mod version;
pub mod analytics {
    pub mod client_manager;
    pub mod events;
    pub use client_manager::*;
    pub use events::*;
}
pub mod pages {
    pub mod admin;
    pub mod analytics;
    pub mod analytics_dashboard;
    pub mod analytics_test;
    pub mod components;
    pub mod game_details;
    pub mod games;
    pub mod home;
    pub mod login;
    pub mod venue_details;
    pub mod venues;

    pub mod contest;
    pub mod contest_details;
    pub mod contests;
    pub mod tracker_start;
    pub mod game_history;
    pub mod help;
    pub mod leaderboards;
    pub mod not_found;
    pub mod player_profile;
    pub mod players;
    pub mod profile;
    pub mod venue_history;
}

use pages::{
    admin::AdminPage, analytics::Analytics, analytics_test::AnalyticsTest, contest::Contest,
    contest_details::ContestDetails, contests::Contests, game_details::GameDetails,
    tracker_start::TrackerStart,
    game_history::GameHistory, games::Games, help::Help, home::Home, leaderboards::Leaderboards, login::Login,
    not_found::NotFound, player_profile::PlayerProfilePage, players::Players, profile::ProfilePage,
    venue_details::VenueDetails, venue_history::VenueHistory, venues::Venues,
};

// Unit test modules only
#[cfg(test)]
mod tests;

#[derive(Clone, Routable, PartialEq, Debug)]
pub enum Route {
    #[at("/")]
    Home,
    #[at("/login")]
    Login,
    #[at("/help")]
    Help,
    #[at("/venues")]
    Venues,
    #[at("/venue/:venue_id")]
    VenueDetails { venue_id: String },
    #[at("/games")]
    Games,
    #[at("/game/:game_id")]
    GameDetails { game_id: String },
    #[at("/analytics")]
    Analytics,
    #[at("/leaderboards")]
    Leaderboards,
    #[at("/players")]
    Players,
    #[at("/player/:player_id")]
    PlayerProfile { player_id: String },
    #[at("/analytics/test")]
    AnalyticsTest,
    #[at("/admin")]
    Admin,

    #[at("/profile")]
    Profile,
    #[at("/contests")]
    Contests,
    #[at("/contests/game/:game_id")]
    ContestsWithGame { game_id: String },
    #[at("/contest/:contest_id")]
    ContestDetails { contest_id: String },
    #[at("/game/:game_id/history")]
    GameHistory { game_id: String },
    #[at("/venue/:venue_id/history")]
    VenueHistory { venue_id: String },
    #[at("/contest/create")]
    Contest,
    #[at("/tracker")]
    TrackerStart,
    #[not_found]
    #[at("/404")]
    NotFound,
}

#[function_component(App)]
fn app() -> Html {
    debug!("App component rendering");
    html! {
        <ConfigLoader>
            <ToastProvider>
                <AuthProvider>
                    <ProfileCacheProvider>
                        <BrowserRouter>
                            <div class="app-container">
                                <a class="skip-link" href="#main-content">{"Skip to content"}</a>
                                <Nav />
                                <main id="main-content" class="flex-1" tabindex="-1">
                                    <Switch<Route> render={switch} />
                                </main>
                                <Footer />
                            </div>
                        </BrowserRouter>
                    </ProfileCacheProvider>
                </AuthProvider>
            </ToastProvider>
        </ConfigLoader>
    }
}

#[function_component(ProtectedRoute)]
pub fn protected_route(props: &Props) -> Html {
    let auth = use_context::<AuthContext>().expect("Auth context not found");
    let toast_context = use_context::<ToastContext>().expect("Toast context not found");
    let is_authenticated = auth
        .state
        .player
        .as_ref()
        .map(|player| !player.id.is_empty())
        .unwrap_or(false);
    let session_expired = auth
        .state
        .error
        .as_ref()
        .map(|e| e.contains("Session expired"))
        .unwrap_or(false);
    let navigator = use_navigator().unwrap();

    // Show toast when session expires
    {
        let toast_context = toast_context.clone();
        use_effect_with(session_expired, move |expired| {
            if *expired {
                let toast = Toast::new(
                    "Your session has expired. Please log in again.".to_string(),
                    ToastType::Warning,
                )
                .with_duration(8000); // Show for 8 seconds
                toast_context.add_toast.emit(toast);
            }
            || ()
        });
    }

    {
        let navigator = navigator.clone();
        use_effect_with(
            (is_authenticated, session_expired),
            move |(is_auth, session_expired)| {
                if !*is_auth || *session_expired {
                    navigator.push(&Route::Login);
                }
                || ()
            },
        );
    }

    if is_authenticated && !session_expired {
        html! {
            <>
                {props.children.clone()}
            </>
        }
    } else {
        html! {}
    }
}

#[derive(Properties, PartialEq)]
pub struct Props {
    pub children: Children,
}

fn analytics_test_allowed() -> bool {
    web_sys::window()
        .and_then(|window| window.location().hostname().ok())
        .map(|host| host == "localhost" || host == "127.0.0.1")
        .unwrap_or(false)
}

fn switch(routes: Route) -> Html {
    debug!("Route switch: {:?}", routes);
    match routes {
        Route::Home => {
            debug!("Rendering Home component");
            html! { <Home /> }
        }
        Route::Login => {
            debug!("Rendering Login component");
            html! { <Login /> }
        }
        Route::Help => {
            debug!("Rendering Help component");
            html! { <Help /> }
        }
        Route::Profile => {
            debug!("Rendering Profile component (protected)");
            html! {
                <ProtectedRoute>
                    <ProfilePage />
                </ProtectedRoute>
            }
        }
        Route::Contests => {
            debug!("Rendering Contests component (protected)");
            html! {
                <ProtectedRoute>
                    <Contests initial_game_id={None::<String>} />
                </ProtectedRoute>
            }
        }
        Route::ContestsWithGame { game_id } => {
            debug!(
                "Rendering Contests component (protected) with game filter: {}",
                game_id
            );
            html! {
                <ProtectedRoute>
                    <Contests initial_game_id={Some(game_id)} />
                </ProtectedRoute>
            }
        }
        Route::Contest => {
            debug!("Rendering Record Contest form (protected)");
            html! {
                <ProtectedRoute>
                    <Contest />
                </ProtectedRoute>
            }
        }
        Route::TrackerStart => {
            debug!("Rendering Start Contest / tracker stub (protected)");
            html! {
                <ProtectedRoute>
                    <TrackerStart />
                </ProtectedRoute>
            }
        }
        Route::ContestDetails { contest_id } => {
            debug!(
                "Rendering Contest details component (protected) with contest_id: {}",
                contest_id
            );
            html! {
                <ProtectedRoute>
                    <ContestDetails contest_id={contest_id} />
                </ProtectedRoute>
            }
        }
        Route::GameHistory { game_id } => {
            debug!(
                "Rendering Game history component (protected) for game: {}",
                game_id
            );
            html! {
                <ProtectedRoute>
                    <GameHistory game_id={game_id} />
                </ProtectedRoute>
            }
        }
        Route::VenueHistory { venue_id } => {
            debug!(
                "Rendering Venue history component (protected) for venue: {}",
                venue_id
            );
            html! {
                <ProtectedRoute>
                    <VenueHistory venue_id={venue_id} />
                </ProtectedRoute>
            }
        }

        Route::Venues => {
            debug!("Rendering Venues component (protected)");
            html! {
                <ProtectedRoute>
                    <Venues />
                </ProtectedRoute>
            }
        }
        Route::VenueDetails { venue_id } => {
            debug!(
                "Rendering Venue details component (protected) for venue: {}",
                venue_id
            );
            html! {
                <ProtectedRoute>
                    <VenueDetails venue_id={venue_id} />
                </ProtectedRoute>
            }
        }
        Route::Games => {
            debug!("Rendering Games component (protected)");
            html! {
                <ProtectedRoute>
                    <Games />
                </ProtectedRoute>
            }
        }
        Route::GameDetails { game_id } => {
            debug!(
                "Rendering Game details component (protected) for game: {}",
                game_id
            );
            html! {
                <ProtectedRoute>
                    <GameDetails game_id={game_id} />
                </ProtectedRoute>
            }
        }
        Route::Analytics => {
            debug!("Rendering Analytics component (protected)");
            html! {
                <ProtectedRoute>
                    <Analytics />
                </ProtectedRoute>
            }
        }
        Route::Leaderboards => {
            debug!("Rendering Leaderboards component");
            html! { <Leaderboards /> }
        }
        Route::Players => {
            debug!("Rendering Players directory (protected)");
            html! {
                <ProtectedRoute>
                    <Players />
                </ProtectedRoute>
            }
        }
        Route::PlayerProfile { player_id } => {
            debug!("Rendering Player profile component (protected)");
            html! {
                <ProtectedRoute>
                    <PlayerProfilePage player_id={player_id} />
                </ProtectedRoute>
            }
        }
        Route::AnalyticsTest => {
            if analytics_test_allowed() {
                debug!("Rendering Analytics Test component (protected)");
                html! {
                    <ProtectedRoute>
                        <AnalyticsTest />
                    </ProtectedRoute>
                }
            } else {
                debug!("Analytics Test is hidden outside local development");
                html! { <NotFound /> }
            }
        }
        Route::Admin => {
            debug!("Rendering Admin component (protected)");
            html! {
                <ProtectedRoute>
                    <AdminPage />
                </ProtectedRoute>
            }
        }

        Route::NotFound => {
            debug!("Rendering 404 Not Found");
            html! { <NotFound /> }
        }
    }
}

#[wasm_bindgen]
pub async fn run_app() -> Result<(), JsValue> {
    info!("Initializing application...");

    // Initialize logging
    wasm_logger::init(wasm_logger::Config::new(log::Level::Debug));
    info!("Logger initialized");

    // Set up panic hook
    console_error_panic_hook::set_once();
    info!("Panic hook set");

    // Mount the app
    info!("Mounting application to #app");
    yew::Renderer::<App>::new().render();
    info!("Application mounted");

    Ok(())
}

// Add a start function that Trunk can call
#[wasm_bindgen(start)]
pub fn start() -> Result<(), JsValue> {
    wasm_bindgen_futures::spawn_local(async {
        run_app().await.expect("Failed to run app");
    });
    Ok(())
}

// Remove test code since we don't need it
// pub fn add(left: u64, right: u64) -> u64 {
//     left + right
// }

// #[cfg(test)]
// mod tests {
//     use super::*;
//     #[test]
//     fn it_works() {
//         let result = add(2, 2);
//         assert_eq!(result, 4);
//     }
// }
