use crate::Route;
use yew::prelude::*;
use yew_router::prelude::*;

#[derive(Properties, PartialEq)]
pub struct NotFoundProps {}

#[function_component(NotFound)]
pub fn not_found(_props: &NotFoundProps) -> Html {
    html! {
        <div class="stg-page">
            <div class="stg-page-inner">
                <div class="stg-card p-8 max-w-xl mx-auto text-center">
                    <h1 class="stg-heading mb-3">{"Page not found"}</h1>
                    <p class="text-muted mb-6">{"That page is not in the club log. Head back to contests or leaderboards."}</p>
                    <div class="flex flex-col sm:flex-row gap-3 justify-center">
                        <Link<Route> to={Route::Contests} classes="stg-btn px-6">
                            {"Contests"}
                        </Link<Route>>
                        <Link<Route> to={Route::Leaderboards} classes="stg-btn-secondary px-6">
                            {"Leaderboards"}
                        </Link<Route>>
                    </div>
                </div>
            </div>
        </div>
    }
}
