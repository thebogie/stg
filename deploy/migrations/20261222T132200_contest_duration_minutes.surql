OPTION IMPORT;

-- Optional play time in minutes. Legacy contests omit this field; readers derive stop - start.
-- SCHEMAFULL contest writes fail until this field is defined.
DEFINE FIELD IF NOT EXISTS duration_minutes ON contest TYPE option<int>;
