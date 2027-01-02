use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;
use std::time::Duration;

pub async fn connect_and_migrate(database_url: &str) -> Result<PgPool, sqlx::Error> {
    let max_conns = std::env::var("DB_MAX_CONNECTIONS")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(15);

    let pool = PgPoolOptions::new()
        .max_connections(max_conns)
        .min_connections(1)
        .idle_timeout(Duration::from_secs(60))
        .max_lifetime(Duration::from_secs(600))
        .acquire_timeout(Duration::from_secs(10))
        .connect(database_url)
        .await?;

    tracing::info!("Connected to PostgreSQL; running migrations...");
    sqlx::migrate!("../migrations").run(&pool).await?;
    tracing::info!("Database migrations complete.");

    Ok(pool)
}
