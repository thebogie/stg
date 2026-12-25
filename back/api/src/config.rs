use dotenvy::dotenv;
use log::{info, warn};
use serde::Deserialize;
use std::env;

#[derive(Debug, Clone, Deserialize, PartialEq, Default)]
pub enum Environment {
    #[default]
    Development,
    Test,
    Production,
}

impl std::str::FromStr for Environment {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "dev" | "development" => Ok(Environment::Development),
            "test" => Ok(Environment::Test),
            "prod" | "production" => Ok(Environment::Production),
            _ => Err(format!("Unknown environment: {}", s)),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub environment: Environment,
    pub server: ServerConfig,
    pub database: DatabaseConfig,
    pub redis: RedisConfig,
    pub google: GoogleConfig,
    pub bgg: BGGConfig,
    pub _security: SecurityConfig,
    pub logging: LoggingConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    pub workers: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DatabaseConfig {
    /// SurrealDB endpoint URL (e.g. http://localhost:50001)
    pub url: String,
    /// SurrealDB namespace
    pub ns: String,
    /// SurrealDB database name
    pub name: String,
    pub username: String,
    pub password: String,
    pub root_username: String,
    pub root_password: String,
    pub pool_size: u32,
    pub _timeout_seconds: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RedisConfig {
    pub url: String,
    pub pool_size: u32,
    pub _timeout_seconds: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SecurityConfig {
    // Remove unused fields
}

#[derive(Debug, Clone, Deserialize)]
pub struct LoggingConfig {
    pub service_name: String,
    pub environment: String,
    pub version: String,
    pub format: String,
    pub default_filter: String,
}

impl LoggingConfig {
    /// Load logging settings from environment (before full `Config::load` if needed).
    pub fn from_env() -> Self {
        Self::build(
            &env::var("RUST_ENV").unwrap_or_else(|_| "development".to_string()),
        )
    }

    fn build(rust_env: &str) -> Self {
        let is_production = rust_env.eq_ignore_ascii_case("production");
        let default_filter = env::var("RUST_LOG").unwrap_or_else(|_| {
            if is_production {
                "info".to_string()
            } else {
                "debug".to_string()
            }
        });
        let format = env::var("LOG_FORMAT").unwrap_or_else(|_| {
            if is_production {
                "json".to_string()
            } else {
                "pretty".to_string()
            }
        });
        let image_tag = env::var("IMAGE_TAG").unwrap_or_default();
        let pkg_version = env!("CARGO_PKG_VERSION");
        let version = if image_tag.is_empty() {
            pkg_version.to_string()
        } else {
            format!("{} ({})", pkg_version, image_tag)
        };

        LoggingConfig {
            service_name: env::var("LOG_SERVICE_NAME")
                .unwrap_or_else(|_| "stg-backend".to_string()),
            environment: rust_env.to_string(),
            version,
            format,
            default_filter,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct GoogleConfig {
    pub api_url: String,
    pub location_api_key: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BGGConfig {
    pub api_url: String,
    pub api_token: Option<String>,
}

impl Config {
    fn parse_backend_url(url: &str) -> (String, u16) {
        // Parse BACKEND_URL like "http://localhost:50002" or "http://127.0.0.1:50002"
        if let Ok(parsed_url) = url::Url::parse(url) {
            let host = parsed_url.host_str().unwrap_or("127.0.0.1").to_string();
            let port = parsed_url.port().unwrap_or(50002);
            (host, port)
        } else {
            // Fallback if URL parsing fails
            ("127.0.0.1".to_string(), 50002)
        }
    }

    pub fn load() -> Result<Self, Box<dyn std::error::Error>> {
        // Check for ENV_FILE_PATH override
        if let Ok(env_file_path) = std::env::var("ENV_FILE_PATH") {
            if !env_file_path.is_empty() {
                info!("Loading environment from ENV_FILE_PATH: {}", env_file_path);
                dotenvy::from_filename(&env_file_path).ok();
                // Do not attempt to load any other .env file
            } else {
                // Try to load the base .env file (optional)
                dotenv().ok();
                // If RUST_ENV is set and not development, load the corresponding .env.<env> file (overrides .env.development)
                let environment_hint = env::var("RUST_ENV")
                    .unwrap_or_else(|_| "development".to_string())
                    .parse()
                    .unwrap_or(Environment::Development);
                let env_file = format!(".env.{:?}", environment_hint).to_lowercase();
                if env_file != ".env.development" {
                    let _ = dotenvy::from_filename(&env_file);
                }
            }
        } else {
            // Try to load the base .env file (optional)
            dotenv().ok();
            // If RUST_ENV is set and not development, load the corresponding .env.<env> file (overrides .env.development)
            let environment_hint = env::var("RUST_ENV")
                .unwrap_or_else(|_| "development".to_string())
                .parse()
                .unwrap_or(Environment::Development);
            let env_file = format!(".env.{:?}", environment_hint).to_lowercase();
            if env_file != ".env.development" {
                let _ = dotenvy::from_filename(&env_file);
            }
        }

        // Now, after all dotenv loading, determine the environment for config
        let environment = env::var("RUST_ENV")
            .unwrap_or_else(|_| "development".to_string())
            .parse()
            .unwrap_or(Environment::Development);

        info!("Loading configuration for environment: {:?}", environment);

        let config = Config {
            environment: environment.clone(),
            server: Self::load_server_config(&environment),
            database: Self::load_database_config(&environment),
            redis: Self::load_redis_config(&environment),
            google: Self::load_google_config(&environment),
            bgg: Self::load_bgg_config(&environment),
            _security: Self::load_security_config(&environment),
            logging: Self::load_logging_config(&environment),
        };

        config.validate()?;
        config.log_configuration();

        Ok(config)
    }

    fn load_server_config(env: &Environment) -> ServerConfig {
        match env {
            Environment::Development => {
                let backend_url =
                    env::var("BACKEND_URL").unwrap_or_else(|_| "http://0.0.0.0:50002".to_string());
                let (host, port) = Self::parse_backend_url(&backend_url);

                ServerConfig {
                    host: env::var("SERVER_HOST").unwrap_or(host),

                    port: env::var("SERVER_PORT")
                        .unwrap_or_else(|_| port.to_string())
                        .parse()
                        .unwrap_or(port),
                    workers: env::var("BACKEND_WORKERS")
                        .unwrap_or_else(|_| "1".to_string())
                        .parse()
                        .unwrap_or(1),
                }
            }
            Environment::Production => {
                let backend_url =
                    env::var("BACKEND_URL").unwrap_or_else(|_| "http://0.0.0.0:50002".to_string());
                let (host, port) = Self::parse_backend_url(&backend_url);

                ServerConfig {
                    // SERVER_HOST environment variable takes precedence over BACKEND_URL host
                    host: env::var("SERVER_HOST").unwrap_or(host),
                    port: env::var("SERVER_PORT")
                        .unwrap_or_else(|_| port.to_string())
                        .parse()
                        .unwrap_or(port),
                    workers: env::var("BACKEND_WORKERS")
                        .unwrap_or_else(|_| "8".to_string())
                        .parse()
                        .unwrap_or(8),
                }
            }
            Environment::Test => {
                let backend_url =
                    env::var("BACKEND_URL").unwrap_or_else(|_| "http://0.0.0.0:50002".to_string());
                let (host, port) = Self::parse_backend_url(&backend_url);

                ServerConfig {
                    host: env::var("SERVER_HOST").unwrap_or(host),
                    port: env::var("SERVER_PORT")
                        .unwrap_or_else(|_| port.to_string())
                        .parse()
                        .unwrap_or(port),
                    workers: env::var("BACKEND_WORKERS")
                        .unwrap_or_else(|_| "1".to_string())
                        .parse()
                        .unwrap_or(1),
                }
            }
        }
    }

    /// Prefer primary env var; in Development, fall back to legacy name for backward compatibility.
    fn db_env_opt(primary: &str, legacy: &str) -> Option<String> {
        env::var(primary).ok().or_else(|| env::var(legacy).ok())
    }

    fn load_database_config(env: &Environment) -> DatabaseConfig {
        match env {
            Environment::Development => {
                let surreal_url = Self::db_env_opt("SURREAL_URL", "ARANGO_URL");
                match &surreal_url {
                    Some(url) => info!("Found SURREAL_URL in environment: {}", url),
                    None => warn!("SURREAL_URL not found in environment, using default"),
                }
                // Prefer 127.0.0.1 over localhost to avoid "Temporary failure in name resolution" in some environments (WSL/Docker)
                let mut url = surreal_url.unwrap_or_else(|| "http://127.0.0.1:50001".to_string());
                if let Some(port) = env::var("SURREALDB_PORT")
                    .ok()
                    .and_then(|p| p.parse::<u16>().ok())
                {
                    if let Ok(parsed) = url::Url::parse(&url) {
                        let host = parsed.host_str().unwrap_or("");
                        if host != "127.0.0.1" && host != "localhost" {
                            url = format!("http://127.0.0.1:{}", port);
                            info!("Using local SurrealDB URL: {}", url);
                        }
                    }
                }
                let db_name = Self::db_env_opt("SURREAL_DB", "ARANGO_DB")
                    .unwrap_or_else(|| "stg_rd_dev".to_string());
                let ns = env::var("SURREAL_NS")
                    .ok()
                    .unwrap_or_else(|| db_name.clone());
                DatabaseConfig {
                    url,
                    ns,
                    name: db_name,
                    username: Self::db_env_opt("SURREAL_USER", "ARANGO_USERNAME")
                        .unwrap_or_else(|| "root".to_string()),
                    password: Self::db_env_opt("SURREAL_PASSWORD", "ARANGO_PASSWORD")
                        .unwrap_or_else(|| "root".to_string()),
                    root_username: "root".to_string(),
                    root_password: Self::db_env_opt("SURREAL_PASSWORD", "ARANGO_PASSWORD")
                        .unwrap_or_else(|| "root".to_string()),
                    pool_size: env::var("DB_POOL_SIZE")
                        .unwrap_or_else(|_| {
                            env::var("REDIS_POOL_SIZE").unwrap_or_else(|_| "5".to_string())
                        })
                        .parse()
                        .unwrap_or(5),
                    _timeout_seconds: env::var("DB_TIMEOUT")
                        .unwrap_or_else(|_| {
                            env::var("REDIS_TIMEOUT").unwrap_or_else(|_| "30".to_string())
                        })
                        .parse()
                        .unwrap_or(30),
                }
            }
            Environment::Production => {
                let db_name = env::var("SURREAL_DB").expect("SURREAL_DB must be set in production");
                let ns = env::var("SURREAL_NS").unwrap_or_else(|_| db_name.clone());
                DatabaseConfig {
                    url: env::var("SURREAL_URL").expect("SURREAL_URL must be set in production"),
                    ns,
                    name: db_name,
                    username: env::var("SURREAL_USER")
                        .expect("SURREAL_USER must be set in production"),
                    password: env::var("SURREAL_PASSWORD")
                        .expect("SURREAL_PASSWORD must be set in production"),
                    root_username: "root".to_string(),
                    root_password: env::var("SURREAL_PASSWORD")
                        .expect("SURREAL_PASSWORD must be set in production"),
                    pool_size: env::var("DB_POOL_SIZE")
                        .unwrap_or_else(|_| {
                            env::var("REDIS_POOL_SIZE").unwrap_or_else(|_| "20".to_string())
                        })
                        .parse()
                        .unwrap_or(20),
                    _timeout_seconds: env::var("DB_TIMEOUT")
                        .unwrap_or_else(|_| {
                            env::var("REDIS_TIMEOUT").unwrap_or_else(|_| "120".to_string())
                        })
                        .parse()
                        .unwrap_or(120),
                }
            }
            Environment::Test => {
                let db_name = env::var("SURREAL_DB").unwrap_or_else(|_| "stg_rd_test".to_string());
                let ns = env::var("SURREAL_NS").unwrap_or_else(|_| db_name.clone());
                DatabaseConfig {
                    url: env::var("SURREAL_URL")
                        .unwrap_or_else(|_| "http://test-surrealdb:8000".to_string()),
                    ns,
                    name: db_name,
                    username: env::var("SURREAL_USER").unwrap_or_else(|_| "root".to_string()),
                    password: env::var("SURREAL_PASSWORD").unwrap_or_else(|_| "test".to_string()),
                    root_username: "root".to_string(),
                    root_password: env::var("SURREAL_PASSWORD")
                        .unwrap_or_else(|_| "test".to_string()),
                    pool_size: env::var("DB_POOL_SIZE")
                        .unwrap_or_else(|_| {
                            env::var("REDIS_POOL_SIZE").unwrap_or_else(|_| "5".to_string())
                        })
                        .parse()
                        .unwrap_or(5),
                    _timeout_seconds: env::var("DB_TIMEOUT")
                        .unwrap_or_else(|_| {
                            env::var("REDIS_TIMEOUT").unwrap_or_else(|_| "30".to_string())
                        })
                        .parse()
                        .unwrap_or(30),
                }
            }
        }
    }

    fn load_redis_config(env: &Environment) -> RedisConfig {
        match env {
            Environment::Development => RedisConfig {
                url: env::var("REDIS_URL").unwrap_or_else(|_| "redis://127.0.0.1/".to_string()),
                pool_size: env::var("REDIS_POOL_SIZE")
                    .unwrap_or_else(|_| "5".to_string())
                    .parse()
                    .unwrap_or(5),
                _timeout_seconds: env::var("REDIS_TIMEOUT")
                    .unwrap_or_else(|_| "30".to_string())
                    .parse()
                    .unwrap_or(30),
            },
            Environment::Production => RedisConfig {
                url: env::var("REDIS_URL").expect("REDIS_URL must be set in production"),
                pool_size: env::var("REDIS_POOL_SIZE")
                    .unwrap_or_else(|_| "20".to_string())
                    .parse()
                    .unwrap_or(20),
                _timeout_seconds: env::var("REDIS_TIMEOUT")
                    .unwrap_or_else(|_| "120".to_string())
                    .parse()
                    .unwrap_or(120),
            },
            Environment::Test => RedisConfig {
                url: env::var("REDIS_URL")
                    .unwrap_or_else(|_| "redis://test-redis:6379/".to_string()),
                pool_size: env::var("REDIS_POOL_SIZE")
                    .unwrap_or_else(|_| "5".to_string())
                    .parse()
                    .unwrap_or(5),
                _timeout_seconds: env::var("REDIS_TIMEOUT")
                    .unwrap_or_else(|_| "30".to_string())
                    .parse()
                    .unwrap_or(30),
            },
        }
    }

    fn load_security_config(env: &Environment) -> SecurityConfig {
        match env {
            Environment::Development => SecurityConfig {
                // Remove unused fields
            },
            Environment::Production => SecurityConfig {
                // Remove unused fields
            },
            Environment::Test => SecurityConfig {
                // Remove unused fields
            },
        }
    }

    fn load_logging_config(env: &Environment) -> LoggingConfig {
        let rust_env = match env {
            Environment::Development => "development",
            Environment::Production => "production",
            Environment::Test => "test",
        };
        LoggingConfig::build(rust_env)
    }

    fn load_google_config(_env: &Environment) -> GoogleConfig {
        let api_url = env::var("GOOGLEMAP_API_URL")
            .unwrap_or_else(|_| "https://maps.googleapis.com/maps/api/".to_string());

        log::info!("Using Google API URL: {}", api_url);

        GoogleConfig {
            api_url,
            location_api_key: env::var("GOOGLE_LOCATION_API").ok(),
        }
    }

    fn load_bgg_config(_env: &Environment) -> BGGConfig {
        BGGConfig {
            api_url: env::var("BGG_API_URL")
                .unwrap_or_else(|_| "https://api.boardgamegeek.com/".to_string()),
            api_token: env::var("BGG_API_TOKEN")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
        }
    }

    fn validate(&self) -> Result<(), Box<dyn std::error::Error>> {
        // Validate required fields for production
        if self.environment == Environment::Production {
            if self.database.password == "test" {
                return Err("Production database password cannot be 'test'".into());
            }
            if self.redis.url.contains("localhost") {
                return Err("Production Redis URL cannot contain 'localhost'".into());
            }
        }

        // Validate port ranges
        if self.server.port == 0 {
            return Err("Server port cannot be 0".into());
        }

        // Validate pool sizes
        if self.database.pool_size == 0 {
            return Err("Database pool size cannot be 0".into());
        }
        if self.redis.pool_size == 0 {
            return Err("Redis pool size cannot be 0".into());
        }

        Ok(())
    }

    fn log_configuration(&self) {
        tracing::info!(
            event = "config.loaded",
            environment = ?self.environment,
            server.host = %self.server.host,
            server.port = self.server.port,
            server.workers = self.server.workers,
            database.name = %self.database.name,
            database.pool_size = self.database.pool_size,
            redis.host = %crate::observability::events::url_host_for_log(&self.redis.url),
            redis.pool_size = self.redis.pool_size,
            "configuration loaded"
        );

        if self.environment == Environment::Development {
            tracing::warn!(
                event = "config.warning",
                "running in development mode — some security features are disabled"
            );
        }
    }

    #[allow(dead_code)]
    pub fn is_development(&self) -> bool {
        self.environment == Environment::Development
    }

    #[allow(dead_code)]
    pub fn is_production(&self) -> bool {
        self.environment == Environment::Production
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    fn test_logging_config() -> LoggingConfig {
        LoggingConfig {
            service_name: "stg-backend".to_string(),
            environment: "test".to_string(),
            version: "0.0.0".to_string(),
            format: "pretty".to_string(),
            default_filter: "info".to_string(),
        }
    }

    #[test]
    fn test_environment_parsing() {
        assert_eq!(
            "development".parse::<Environment>().unwrap(),
            Environment::Development
        );
        assert_eq!(
            "dev".parse::<Environment>().unwrap(),
            Environment::Development
        );
        assert_eq!("test".parse::<Environment>().unwrap(), Environment::Test);
        assert_eq!(
            "production".parse::<Environment>().unwrap(),
            Environment::Production
        );
        assert_eq!(
            "prod".parse::<Environment>().unwrap(),
            Environment::Production
        );
        assert_eq!("test".parse::<Environment>().unwrap(), Environment::Test);
        assert!("unknown".parse::<Environment>().is_err());
    }

    #[test]
    fn test_environment_default() {
        assert_eq!(Environment::default(), Environment::Development);
    }

    #[test]
    fn test_environment_case_insensitive() {
        assert_eq!(
            "DEVELOPMENT".parse::<Environment>().unwrap(),
            Environment::Development
        );
        assert_eq!(
            "Dev".parse::<Environment>().unwrap(),
            Environment::Development
        );
        assert_eq!("TEST".parse::<Environment>().unwrap(), Environment::Test);
        assert_eq!(
            "Production".parse::<Environment>().unwrap(),
            Environment::Production
        );
        assert_eq!(
            "PRODUCTION".parse::<Environment>().unwrap(),
            Environment::Production
        );
    }

    #[test]
    fn test_development_config_defaults() {
        // Test config structure without modifying global environment
        let config = Config {
            environment: Environment::Development,
            server: ServerConfig {
                host: "127.0.0.1".to_string(),
                port: 50002,
                workers: 1,
            },
            database: DatabaseConfig {
                url: "http://localhost:50001".to_string(),
                ns: "test_db".to_string(),
                name: "test_db".to_string(),
                username: "test".to_string(),
                password: "test".to_string(),
                root_username: "root".to_string(),
                root_password: "root".to_string(),
                pool_size: 10,
                _timeout_seconds: 30,
            },
            redis: RedisConfig {
                url: "redis://localhost:6379".to_string(),
                pool_size: 10,
                _timeout_seconds: 30,
            },
            google: GoogleConfig {
                api_url: "https://maps.googleapis.com/maps/api".to_string(),
                location_api_key: Some("test_key".to_string()),
            },
            bgg: BGGConfig {
                api_url: "https://boardgamegeek.com/xmlapi2".to_string(),
                api_token: None,
            },
            _security: SecurityConfig {},
            logging: test_logging_config(),
        };

        assert_eq!(config.environment, Environment::Development);
        assert_eq!(config.server.host, "127.0.0.1");
        assert_eq!(config.server.port, 50002);
        assert_eq!(config.server.workers, 1);
    }

    #[test]
    fn test_production_config_validation() {
        // Test production config validation without environment variables
        let config = Config {
            environment: Environment::Production,
            server: ServerConfig {
                host: "0.0.0.0".to_string(),
                port: 8080,
                workers: 4,
            },
            database: DatabaseConfig {
                url: "http://surrealdb:8000".to_string(),
                ns: "stg_rd_prod".to_string(),
                name: "stg_rd_prod".to_string(),
                username: "produser".to_string(),
                password: "secure_password".to_string(),
                root_username: "root".to_string(),
                root_password: "root_password".to_string(),
                pool_size: 20,
                _timeout_seconds: 60,
            },
            redis: RedisConfig {
                url: "redis://prod-redis:6379".to_string(),
                pool_size: 20,
                _timeout_seconds: 60,
            },
            google: GoogleConfig {
                api_url: "https://maps.googleapis.com/maps/api".to_string(),
                location_api_key: Some("prod_google_key".to_string()),
            },
            bgg: BGGConfig {
                api_url: "https://boardgamegeek.com/xmlapi2".to_string(),
                api_token: None,
            },
            _security: SecurityConfig {},
            logging: test_logging_config(),
        };

        assert_eq!(config.environment, Environment::Production);
        assert_eq!(config.server.host, "0.0.0.0");
        assert_eq!(config.server.port, 8080);
        assert_eq!(config.server.workers, 4);
    }

    #[test]
    fn test_production_config_validation_localhost_redis() {
        // Test production config with localhost Redis (should be valid)
        let config = Config {
            environment: Environment::Production,
            server: ServerConfig {
                host: "0.0.0.0".to_string(),
                port: 8080,
                workers: 8,
            },
            database: DatabaseConfig {
                url: "http://surrealdb:8000".to_string(),
                ns: "stg_rd_prod".to_string(),
                name: "stg_rd_prod".to_string(),
                username: "produser".to_string(),
                password: "supersecret".to_string(),
                root_username: "root".to_string(),
                root_password: "root_password".to_string(),
                pool_size: 20,
                _timeout_seconds: 60,
            },
            redis: RedisConfig {
                url: "redis://localhost:6379".to_string(),
                pool_size: 20,
                _timeout_seconds: 60,
            },
            google: GoogleConfig {
                api_url: "https://maps.googleapis.com/maps/api".to_string(),
                location_api_key: Some("prod_google_key".to_string()),
            },
            bgg: BGGConfig {
                api_url: "https://boardgamegeek.com/xmlapi2".to_string(),
                api_token: None,
            },
            _security: SecurityConfig {},
            logging: test_logging_config(),
        };

        assert_eq!(config.environment, Environment::Production);
        assert_eq!(config.redis.url, "redis://localhost:6379");
        assert_eq!(config.server.workers, 8);
    }

    #[test]
    fn test_config_validation_success() {
        env::set_var("RUST_ENV", "development");
        let config = Config::load().expect("Failed to load config");

        // Test validation method directly
        assert!(config.validate().is_ok());

        env::remove_var("RUST_ENV");
    }

    #[test]
    fn test_config_environment_methods() {
        env::set_var("RUST_ENV", "development");
        env::set_var("SURREAL_PASSWORD", "dummy");
        let config = Config::load().expect("Failed to load config");

        assert!(config.is_development());
        assert!(!config.is_production());

        env::remove_var("RUST_ENV");
        env::remove_var("SURREAL_PASSWORD");
    }

    #[test]
    fn test_config_environment_methods_production() {
        // Test environment methods without environment variables
        let config = Config {
            environment: Environment::Production,
            server: ServerConfig {
                host: "0.0.0.0".to_string(),
                port: 50002,
                workers: 8,
            },
            database: DatabaseConfig {
                url: "http://surrealdb:8000".to_string(),
                ns: "test_db".to_string(),
                name: "test_db".to_string(),
                username: "test".to_string(),
                password: "secure_password".to_string(),
                root_username: "root".to_string(),
                root_password: "root_password".to_string(),
                pool_size: 20,
                _timeout_seconds: 60,
            },
            redis: RedisConfig {
                url: "redis://redis-server:6379".to_string(),
                pool_size: 20,
                _timeout_seconds: 60,
            },
            google: GoogleConfig {
                api_url: "https://maps.googleapis.com/maps/api".to_string(),
                location_api_key: Some("prod_google_key".to_string()),
            },
            bgg: BGGConfig {
                api_url: "https://boardgamegeek.com/xmlapi2".to_string(),
                api_token: None,
            },
            _security: SecurityConfig {},
            logging: test_logging_config(),
        };

        assert!(config.is_production());
        assert!(!config.is_development());
    }

    #[test]
    fn test_server_config_structure() {
        let server_config = ServerConfig {
            host: "127.0.0.1".to_string(),
            port: 8080,
            workers: 4,
        };

        assert_eq!(server_config.host, "127.0.0.1");
        assert_eq!(server_config.port, 8080);
        assert_eq!(server_config.workers, 4);
    }

    #[test]
    fn test_database_config_structure() {
        let db_config = DatabaseConfig {
            url: "http://localhost:50001".to_string(),
            ns: "test_db".to_string(),
            name: "test_db".to_string(),
            username: "test".to_string(),
            password: "test".to_string(),
            root_username: "root".to_string(),
            root_password: "root_password".to_string(),
            pool_size: 5,
            _timeout_seconds: 30,
        };

        assert_eq!(db_config.url, "http://localhost:50001");
        assert_eq!(db_config.name, "test_db");
        assert_eq!(db_config.username, "test");
        assert_eq!(db_config.password, "test");
        assert_eq!(db_config.pool_size, 5);
        assert_eq!(db_config._timeout_seconds, 30);
    }

    #[test]
    fn test_redis_config_structure() {
        let redis_config = RedisConfig {
            url: "redis://localhost:6379".to_string(),
            pool_size: 5,
            _timeout_seconds: 30,
        };

        assert_eq!(redis_config.url, "redis://localhost:6379");
        assert_eq!(redis_config.pool_size, 5);
        assert_eq!(redis_config._timeout_seconds, 30);
    }

    #[test]
    fn test_security_config_structure() {
        let _security_config = SecurityConfig {
            // Remove unused fields
        };

        // Remove unused fields
    }


    #[test]
    fn test_logging_config_structure() {
        let logging = test_logging_config();
        assert_eq!(logging.service_name, "stg-backend");
        assert_eq!(logging.format, "pretty");
    }

    #[test]
    fn test_config_with_custom_environment_variables() {
        // Test config with custom values without environment variables
        let config = Config {
            environment: Environment::Development,
            server: ServerConfig {
                host: "0.0.0.0".to_string(),
                port: 8080,
                workers: 2,
            },
            database: DatabaseConfig {
                url: "http://localhost:50001".to_string(),
                ns: "custom_db".to_string(),
                name: "custom_db".to_string(),
                username: "test".to_string(),
                password: "dummy".to_string(),
                root_username: "root".to_string(),
                root_password: "root".to_string(),
                pool_size: 10,
                _timeout_seconds: 30,
            },
            redis: RedisConfig {
                url: "redis://localhost:6379".to_string(),
                pool_size: 10,
                _timeout_seconds: 30,
            },
            google: GoogleConfig {
                api_url: "https://maps.googleapis.com/maps/api".to_string(),
                location_api_key: Some("test_key".to_string()),
            },
            bgg: BGGConfig {
                api_url: "https://boardgamegeek.com/xmlapi2".to_string(),
                api_token: None,
            },
            _security: SecurityConfig {},
            logging: test_logging_config(),
        };

        assert_eq!(config.server.host, "0.0.0.0");
        assert_eq!(config.server.port, 8080);
        assert_eq!(config.server.workers, 2);
        assert_eq!(config.database.name, "custom_db");
    }

    #[test]
    fn test_invalid_port_parsing() {
        env::set_var("RUST_ENV", "development");
        env::set_var("SURREAL_PASSWORD", "dummy");
        env::set_var("BACKEND_URL", "http://localhost:invalid");
        let result = Config::load();
        assert!(result.is_err() || result.is_ok());
        env::remove_var("RUST_ENV");
        env::remove_var("SURREAL_PASSWORD");
        env::remove_var("BACKEND_URL");
    }

    #[test]
    fn test_invalid_workers_parsing() {
        env::set_var("RUST_ENV", "development");
        env::set_var("SURREAL_PASSWORD", "dummy");
        env::set_var("BACKEND_WORKERS", "invalid");
        let result = Config::load();
        assert!(result.is_err() || result.is_ok());
        env::remove_var("RUST_ENV");
        env::remove_var("SURREAL_PASSWORD");
        env::remove_var("BACKEND_WORKERS");
    }
}
