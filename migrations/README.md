# Migrations

sqlx migrations, applied in order when the server starts (`db::migrate`). Name new files `<UTC timestamp>_<what>.sql`, for example `20261205120000_members.sql`, and never edit one that has reached `main`: add another.
