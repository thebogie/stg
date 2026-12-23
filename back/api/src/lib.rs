//! Backend HTTP API (Actix). Test builds: see `cfg_attr(test, allow(...))` for clippy noise from placeholder tests.
#![cfg_attr(
    test,
    allow(
        clippy::assertions_on_constants,
        clippy::module_inception,
        clippy::new_ret_no_self,
        clippy::nonminimal_bool
    )
)]

pub mod admin;
pub mod auth;
pub mod ai;
pub mod bgg_catalog;
pub mod cache;
pub mod config;
pub mod contest;
pub mod db;
pub mod error;
pub mod game;
pub mod health;
pub mod metrics;
pub mod middleware;
pub mod player;
pub mod surreal_helpers;
pub mod third_party;
pub mod venue;
pub mod timezone {
    pub mod controller;
}
pub mod analytics {
    pub mod cache;
    pub mod controller;
    pub mod engine;
    pub mod repository;
    pub mod tab_metrics;
    pub mod usecase;
    pub mod visualization;

    pub use cache::{
        AnalyticsCache, AnalyticsCacheKind, CacheKeys, CacheStats, CacheTTL, RedisAnalyticsCache,
    };
    pub use controller::AnalyticsController;
    pub use engine::AnalyticsEngine;
    pub use repository::AnalyticsRepository;
    pub use usecase::AnalyticsUseCase;
    pub use visualization::{
        AnalyticsVisualization, Chart, ChartConfig, ChartData, ChartFormat, ChartSeries, ChartType,
        DataPoint, ExportOptions,
    };
}

pub mod client_analytics {
    pub mod controller;
    pub mod repository;
    pub mod usecase;

    pub use controller::ClientAnalyticsController;
    pub use repository::{ClientAnalyticsRepository, ClientAnalyticsRepositoryImpl};
    pub use usecase::{ClientAnalyticsUseCase, ClientAnalyticsUseCaseImpl};
}

pub mod ratings {
    pub mod controller;
    pub mod base_game;
    pub mod glicko;
    pub mod openskill;
    pub mod repository;
    pub mod scheduler;
    pub mod usecase;
}

pub mod sell;

pub mod migration {
    pub mod timezone_migration;
}

pub mod observability;
pub mod openapi;

// Unit test modules only
#[cfg(test)]
mod tests;

#[cfg(test)]
mod ratings_tests;

#[cfg(test)]
mod normalization_tests;

#[cfg(test)]
mod game_venue_history_tests;

#[cfg(test)]
mod utility_tests;

#[cfg(test)]
mod auth_tests;

#[cfg(test)]
mod error_tests;

#[cfg(test)]
mod config_tests;

#[cfg(test)]
mod game_tests;

#[cfg(test)]
mod contest_tests;

#[cfg(test)]
mod visualization_tests;

#[cfg(test)]
mod analytics_tests;

#[cfg(test)]
mod player_tests;

#[cfg(test)]
mod game_controller_tests;

#[cfg(test)]
mod sell_tests;

// Controller tests are in their respective modules
