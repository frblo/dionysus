mod admin;
mod app;
mod auth;
mod authz;
mod cli;
mod config;
mod db;
mod logging;
mod rooms;
mod state;
mod ttl_store;
mod ws;

use std::net::SocketAddr;

use clap::Parser;
use sqlx::PgPool;

use crate::{
    auth::{AuthManager, IdentityStore, UserEvents},
    cli::{Cli, CliEngine},
    db::Db,
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    let config = config::Config::new()?;

    logging::init_tracing(&config, cli.some())?;

    std::panic::set_hook(Box::new(|info| {
        tracing::error!(panic = %info, "panic occurred");
    }));

    let pool = PgPool::connect(&config.database.url).await?;
    tracing::info!("connected to database");

    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .expect("Failed to apply database migrations");
    tracing::info!("database migrations applied");

    let db = Db::new(pool);

    if cli.some() {
        let identity = IdentityStore::new(db.clone());
        let authz = state::build_authz(db, config.hive.as_ref(), UserEvents::new())?;
        let cli_engine = CliEngine::new(cli, identity, authz);
        cli_engine.run().await?;
    } else {
        let auth = AuthManager::new(&config, db.clone()).await?;

        let state = state::AppState::new(db, auth, config.hive.as_ref()).await?;

        let addr: SocketAddr = SocketAddr::new(config.listener.ip, config.listener.port);

        let app = app::router(state);
        tracing::info!("application initialized");

        let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
        tracing::info!(addr = %listener.local_addr().unwrap(), "listening for connections");

        axum::serve(listener, app.into_make_service())
            .await
            .unwrap();
    }

    Ok(())
}
