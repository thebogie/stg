OPTION IMPORT;

-- Published player count and play time cached from BGG for game pages.
DEFINE FIELD IF NOT EXISTS min_players ON game TYPE option<int>;
DEFINE FIELD IF NOT EXISTS max_players ON game TYPE option<int>;
DEFINE FIELD IF NOT EXISTS min_play_minutes ON game TYPE option<int>;
DEFINE FIELD IF NOT EXISTS max_play_minutes ON game TYPE option<int>;
DEFINE FIELD IF NOT EXISTS play_facts_fetched_at ON game TYPE option<datetime>;
