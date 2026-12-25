use crate::Route;
use yew::prelude::*;
use yew_router::prelude::*;

#[function_component(Help)]
pub fn help() -> Html {
    html! {
        <div class="stg-page">
            <div class="stg-page-inner">
                <div class="stg-card p-6 sm:p-8 mb-6">
                    <p class="text-sm font-semibold tracking-wide uppercase text-felt mb-2">{"Help"}</p>
                    <h1 class="stg-heading mb-3">{"How Smack Talk Gaming works"}</h1>
                    <p class="text-muted text-lg max-w-2xl">
                        {"STG is a club contest log. After a game is finished, someone records the venue, games, players, and outcomes. The site then keeps history and ratings for the club."}
                    </p>
                </div>

                <div class="space-y-4">
                    <section class="stg-card p-5 sm:p-6">
                        <h2 class="font-serif text-xl font-semibold text-ink mb-2">{"What can I do without an account?"}</h2>
                        <p class="text-muted">
                            {"Guests can read this help page, view "}
                            <Link<Route> to={Route::Leaderboards} classes="font-semibold text-felt hover:text-felt-700">{"Leaderboards"}</Link<Route>>
                            {", and open the home page. Contest history, games, venues, players, and recording a contest require a club login."}
                        </p>
                    </section>

                    <section class="stg-card p-5 sm:p-6">
                        <h2 class="font-serif text-xl font-semibold text-ink mb-2">{"How do I get an account?"}</h2>
                        <p class="text-muted">
                            {"Club admins create player accounts. If you need access or a password reset, ask an admin. After you log in, confirm your handle in Profile settings."}
                        </p>
                    </section>

                    <section class="stg-card p-5 sm:p-6">
                        <h2 class="font-serif text-xl font-semibold text-ink mb-2">{"How do I record a contest?"}</h2>
                        <p class="text-muted mb-3">
                            {"Use Record contest after the table is done. Fill it like a scoresheet: venue, base game and expansions, then players in finishing order. Scores are optional. A draft is kept if you leave the form."}
                        </p>
                        <p class="text-muted">
                            {"Start contest is for the STG app at the table. The website is for recording the result afterward."}
                        </p>
                    </section>

                    <section class="stg-card p-5 sm:p-6">
                        <h2 class="font-serif text-xl font-semibold text-ink mb-2">{"Why is my contest not in search yet?"}</h2>
                        <p class="text-muted">
                            {"New contests stay pending until a moderator approves them. You can still open your own contest while it is waiting. Rejected contests stay hidden from public listings."}
                        </p>
                    </section>

                    <section class="stg-card p-5 sm:p-6">
                        <h2 class="font-serif text-xl font-semibold text-ink mb-2">{"How do ratings work?"}</h2>
                        <p class="text-muted mb-3">
                            {"Each base game has its own OpenSkill rating. A strong Azul record does not change someone’s Wingspan rating. If a contest lists expansions, those extra titles count toward the first game, which is the base game."}
                        </p>
                        <p class="text-muted mb-3">
                            {"Ratings move only after a moderator approves the contest. The site uses finishing order, not the raw score, because a 40 in one game is not the same as a 40 in another."}
                        </p>
                        <p class="text-muted mb-3">
                            {"New players start near 1500. The displayed number stays conservative until someone has played that game enough times. A player who is new to a game can still be unproven even if they are strong at something else."}
                        </p>
                        <p class="text-muted">
                            {"The overall Skill Rating board is a club standing across games. Open a game to see who is rated for that title."}
                        </p>
                    </section>

                    <section class="stg-card p-5 sm:p-6">
                        <h2 class="font-serif text-xl font-semibold text-ink mb-2">{"How do leaderboards and scores work?"}</h2>
                        <p class="text-muted">
                            {"Leaderboards rank players inside a category. Skill Rating uses the OpenSkill standing for that view. Contest scores belong to that game and contest. A score from one game is not compared with a score from another game."}
                        </p>
                    </section>

                    <section class="stg-card p-5 sm:p-6" id="moderation">
                        <h2 class="font-serif text-xl font-semibold text-ink mb-2">{"Contest moderation"}</h2>
                        <p class="text-muted mb-3">
                            {"New contests are submitted in a pending state. They appear in public search and listings only after an administrator approves them. Moderators may reject a submission and optionally leave a short note for the organizer."}
                        </p>
                        <p class="text-muted mb-3">
                            {"This process is community moderation to keep listings appropriate for the site. It is not legal advice and does not create a lawyer–client relationship. Organizers remain responsible for their events and compliance with applicable laws and venue rules."}
                        </p>
                        <p class="text-sm text-muted">
                            {"This is the club contest moderation policy."}
                        </p>
                    </section>
                </div>
            </div>
        </div>
    }
}
