OPTION IMPORT;

-- OpenSkill per-base-game ratings. Old Glicko fields stay optional so existing rows remain readable until rebuild.
DEFINE FIELD IF NOT EXISTS mu ON rating_latest TYPE option<float>;
DEFINE FIELD IF NOT EXISTS sigma ON rating_latest TYPE option<float>;
DEFINE FIELD IF NOT EXISTS ordinal ON rating_latest TYPE option<float>;
DEFINE FIELD IF NOT EXISTS last_played_at ON rating_latest TYPE option<datetime>;

DEFINE FIELD IF NOT EXISTS mu ON rating_history TYPE option<float>;
DEFINE FIELD IF NOT EXISTS sigma ON rating_history TYPE option<float>;
DEFINE FIELD IF NOT EXISTS ordinal ON rating_history TYPE option<float>;
DEFINE FIELD IF NOT EXISTS contest_id ON rating_history TYPE option<string>;
DEFINE FIELD IF NOT EXISTS contest_start ON rating_history TYPE option<datetime>;
DEFINE FIELD IF NOT EXISTS rating ON rating_latest TYPE option<float>;
DEFINE FIELD IF NOT EXISTS rating ON rating_history TYPE option<float>;

-- Cached BGG expansion -> base game mapping used by rating scope.
DEFINE TABLE IF NOT EXISTS bgg_base_game SCHEMAFULL;
DEFINE FIELD IF NOT EXISTS bgg_id ON bgg_base_game TYPE int;
DEFINE FIELD IF NOT EXISTS base_bgg_id ON bgg_base_game TYPE int;
DEFINE FIELD IF NOT EXISTS is_expansion ON bgg_base_game TYPE bool;
DEFINE FIELD IF NOT EXISTS updated_at ON bgg_base_game TYPE datetime;
DEFINE INDEX IF NOT EXISTS bgg_base_game_bgg_id ON TABLE bgg_base_game COLUMNS bgg_id UNIQUE;
