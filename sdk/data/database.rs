//! Postgres pools sized by what a process does with the database, so idle
//! services hand their connections back and the server's limit holds however
//! many small services share it.
//!
//! Every setting can be overridden without a rebuild, most specific first:
//! `DB_POOL_<NAME>_<KEY>`, then `DB_POOL_<ROLE>_<KEY>`, where NAME is the pool
//! name upper-cased with anything not alphanumeric turned into `_`, ROLE is
//! PRIMARY, SECONDARY, JOB or HELD, and KEY is MAX, MIN, IDLE_SECS,
//! LIFETIME_SECS or ACQUIRE_SECS. `DB_POOL_STATS_SECS` logs each pool's size
//! and idle count at that interval.

use std::str::FromStr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoolRole {
    /// A service's main database under real load.
    Primary,
    /// A database a service touches now and then.
    Secondary,
    /// A bot's or background job's database.
    Job,
    /// Connections checked out for as long as a lock or a LISTEN lasts.
    Held,
}

impl PoolRole {
    pub fn as_str(self) -> &'static str {
        match self {
            PoolRole::Primary => "primary",
            PoolRole::Secondary => "secondary",
            PoolRole::Job => "job",
            PoolRole::Held => "held",
        }
    }

    pub fn defaults(self) -> PoolSettings {
        let (max_connections, acquire_secs) = match self {
            PoolRole::Primary => (12, 5),
            PoolRole::Secondary => (2, 5),
            PoolRole::Job => (3, 5),
            PoolRole::Held => (8, 10),
        };
        PoolSettings {
            max_connections,
            min_connections: 0,
            idle_timeout: Duration::from_secs(90),
            // Idle connections are reused oldest first, so a steady trickle of
            // queries keeps every one of them younger than the idle timeout; the
            // lifetime is what shrinks a pool back to the load it really has.
            max_lifetime: Duration::from_secs(10 * 60),
            acquire_timeout: Duration::from_secs(acquire_secs),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolSettings {
    pub max_connections: u32,
    pub min_connections: u32,
    pub idle_timeout: Duration,
    pub max_lifetime: Duration,
    pub acquire_timeout: Duration,
}

impl PoolSettings {
    pub fn from_env(name: &str, role: PoolRole) -> Self {
        Self::resolve(name, role, |key| std::env::var(key).ok())
    }

    pub fn resolve(name: &str, role: PoolRole, lookup: impl Fn(&str) -> Option<String>) -> Self {
        let name_prefix = format!("DB_POOL_{}_", env_key(name));
        let role_prefix = format!("DB_POOL_{}_", role.as_str().to_uppercase());
        let read = |key: &str| -> Option<u64> {
            [&name_prefix, &role_prefix]
                .iter()
                .find_map(|prefix| lookup(&format!("{prefix}{key}")))
                .and_then(|value| value.trim().parse().ok())
        };
        let defaults = role.defaults();
        let max_connections =
            read("MAX").map_or(defaults.max_connections, |v| v.clamp(1, 1000) as u32);
        let secs = |key, default: Duration| read(key).map_or(default, Duration::from_secs);
        Self {
            max_connections,
            min_connections: read("MIN").map_or(defaults.min_connections, |v| {
                v.min(max_connections as u64) as u32
            }),
            idle_timeout: secs("IDLE_SECS", defaults.idle_timeout),
            max_lifetime: secs("LIFETIME_SECS", defaults.max_lifetime),
            acquire_timeout: secs("ACQUIRE_SECS", defaults.acquire_timeout)
                .max(Duration::from_secs(1)),
        }
    }

    pub fn options(&self) -> PgPoolOptions {
        PgPoolOptions::new()
            .max_connections(self.max_connections)
            .min_connections(self.min_connections)
            .idle_timeout(self.idle_timeout)
            .max_lifetime(self.max_lifetime)
            .acquire_timeout(self.acquire_timeout)
    }
}

fn env_key(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

fn connect_options(name: &str, url: &str) -> Result<PgConnectOptions, sqlx::Error> {
    Ok(PgConnectOptions::from_str(url)?.application_name(&application_name(name)))
}

/// `<binary>/<pool>`, so pg_stat_activity says who holds each connection.
fn application_name(name: &str) -> String {
    let process = std::env::current_exe()
        .ok()
        .and_then(|path| {
            path.file_name()
                .map(|file| file.to_string_lossy().into_owned())
        })
        .unwrap_or_default();
    format!("{process}/{name}").chars().take(63).collect()
}

/// Opens the pool and checks the database is reachable with one connection,
/// which is handed back once it has been idle for the idle timeout.
pub async fn connect(name: &str, role: PoolRole, url: &str) -> Result<PgPool, sqlx::Error> {
    let settings = PoolSettings::from_env(name, role);
    let pool = settings
        .options()
        .connect_with(connect_options(name, url)?)
        .await?;
    announce(name, role, &settings, &pool);
    Ok(pool)
}

/// Makes the pool without connecting; the first query opens a connection.
pub fn connect_lazy(name: &str, role: PoolRole, url: &str) -> Result<PgPool, sqlx::Error> {
    Ok(connect_lazy_with(name, role, connect_options(name, url)?))
}

pub fn connect_lazy_with(name: &str, role: PoolRole, options: PgConnectOptions) -> PgPool {
    let settings = PoolSettings::from_env(name, role);
    let options = options.application_name(&application_name(name));
    let pool = settings.options().connect_lazy_with(options);
    announce(name, role, &settings, &pool);
    pool
}

/// A job-sized pool named after its database, for callers that don't say what
/// they use it for.
pub async fn create_connection(url: &str) -> Arc<sqlx::Pool<sqlx::Postgres>> {
    let name = database_name(url).unwrap_or("db");
    match connect(name, PoolRole::Job, url).await {
        Ok(pool) => Arc::new(pool),
        Err(error) => panic!("connecting the {name} pool: {error}"),
    }
}

fn database_name(url: &str) -> Option<&str> {
    let path = url.split_once('?').map_or(url, |(base, _)| base);
    let (_, name) = path.rsplit_once('/')?;
    (!name.is_empty() && !name.contains('@')).then_some(name)
}

fn announce(name: &str, role: PoolRole, settings: &PoolSettings, pool: &PgPool) {
    let database = pool
        .connect_options()
        .get_database()
        .unwrap_or("")
        .to_string();
    tracing::info!(
        pool = name,
        database,
        role = role.as_str(),
        max = settings.max_connections,
        min = settings.min_connections,
        idle_secs = settings.idle_timeout.as_secs(),
        acquire_secs = settings.acquire_timeout.as_secs(),
        "database pool"
    );
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    let stats_every = std::env::var("DB_POOL_STATS_SECS")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|secs| *secs > 0)
        .map(Duration::from_secs);
    runtime.spawn(watch(
        name.to_string(),
        pool.clone(),
        settings.max_connections,
        stats_every,
    ));
}

/// Warns, naming the pool, while every connection is busy, since that is when
/// requests start waiting and then failing with a pool timeout.
async fn watch(name: String, pool: PgPool, max: u32, stats_every: Option<Duration>) {
    const CHECK: Duration = Duration::from_secs(2);
    const WARN_EVERY: Duration = Duration::from_secs(60);
    let mut last_warned: Option<Instant> = None;
    let mut last_stats = Instant::now();
    while !pool.is_closed() {
        tokio::time::sleep(CHECK).await;
        let size = pool.size();
        let idle = pool.num_idle();
        if size >= max && idle == 0 && last_warned.is_none_or(|at| at.elapsed() >= WARN_EVERY) {
            tracing::warn!(pool = %name, size, max, "database pool exhausted: every connection is in use");
            last_warned = Some(Instant::now());
        }
        if let Some(every) = stats_every {
            if last_stats.elapsed() >= every {
                tracing::info!(pool = %name, size, idle, max, "database pool stats");
                last_stats = Instant::now();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn resolve(name: &str, role: PoolRole, env: &[(&str, &str)]) -> PoolSettings {
        let env: HashMap<String, String> = env
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        PoolSettings::resolve(name, role, |key| env.get(key).cloned())
    }

    #[test]
    fn role_defaults_hold_nothing_when_idle() {
        for role in [
            PoolRole::Primary,
            PoolRole::Secondary,
            PoolRole::Job,
            PoolRole::Held,
        ] {
            let settings = role.defaults();
            assert_eq!(settings.min_connections, 0, "{role:?}");
            assert_eq!(settings.idle_timeout, Duration::from_secs(90), "{role:?}");
            assert_eq!(settings.max_lifetime, Duration::from_secs(600), "{role:?}");
            assert!(
                settings.acquire_timeout <= Duration::from_secs(10),
                "{role:?}"
            );
        }
        assert_eq!(PoolRole::Primary.defaults().max_connections, 12);
        assert_eq!(PoolRole::Secondary.defaults().max_connections, 2);
        assert_eq!(PoolRole::Job.defaults().max_connections, 3);
        assert_eq!(PoolRole::Held.defaults().max_connections, 8);
    }

    #[test]
    fn no_env_gives_role_defaults() {
        assert_eq!(
            resolve("talky", PoolRole::Primary, &[]),
            PoolRole::Primary.defaults()
        );
    }

    #[test]
    fn role_env_overrides_defaults() {
        let settings = resolve(
            "talky",
            PoolRole::Job,
            &[
                ("DB_POOL_JOB_MAX", "5"),
                ("DB_POOL_JOB_IDLE_SECS", "30"),
                ("DB_POOL_PRIMARY_MAX", "40"),
            ],
        );
        assert_eq!(settings.max_connections, 5);
        assert_eq!(settings.idle_timeout, Duration::from_secs(30));
        assert_eq!(
            settings.acquire_timeout,
            PoolRole::Job.defaults().acquire_timeout
        );
    }

    #[test]
    fn pool_env_beats_role_env() {
        let settings = resolve(
            "daily-earworm",
            PoolRole::Secondary,
            &[
                ("DB_POOL_SECONDARY_MAX", "4"),
                ("DB_POOL_DAILY_EARWORM_MAX", "1"),
                ("DB_POOL_DAILY_EARWORM_ACQUIRE_SECS", "2"),
                ("DB_POOL_DAILY_EARWORM_LIFETIME_SECS", "300"),
            ],
        );
        assert_eq!(settings.max_connections, 1);
        assert_eq!(settings.acquire_timeout, Duration::from_secs(2));
        assert_eq!(settings.max_lifetime, Duration::from_secs(300));
    }

    #[test]
    fn nonsense_values_are_ignored_or_clamped() {
        let settings = resolve(
            "talky",
            PoolRole::Primary,
            &[
                ("DB_POOL_TALKY_MAX", "0"),
                ("DB_POOL_TALKY_MIN", "9"),
                ("DB_POOL_TALKY_IDLE_SECS", "soon"),
                ("DB_POOL_TALKY_ACQUIRE_SECS", "0"),
            ],
        );
        assert_eq!(settings.max_connections, 1);
        assert_eq!(settings.min_connections, 1);
        assert_eq!(
            settings.idle_timeout,
            PoolRole::Primary.defaults().idle_timeout
        );
        assert_eq!(settings.acquire_timeout, Duration::from_secs(1));
    }

    #[tokio::test]
    #[ignore = "requires DB_POOL_TEST_DATABASE_URL"]
    async fn a_full_pool_fails_fast_instead_of_hanging() {
        let url = std::env::var("DB_POOL_TEST_DATABASE_URL").expect("DB_POOL_TEST_DATABASE_URL");
        std::env::set_var("DB_POOL_FULL_TEST_MAX", "1");
        std::env::set_var("DB_POOL_FULL_TEST_ACQUIRE_SECS", "1");
        let pool = connect("full-test", PoolRole::Primary, &url).await.unwrap();
        let held = pool.acquire().await.unwrap();
        let started = Instant::now();
        let error = pool.acquire().await.unwrap_err();
        assert!(matches!(error, sqlx::Error::PoolTimedOut), "{error}");
        assert!(started.elapsed() < Duration::from_secs(3));
        drop(held);
        let name: String = sqlx::query_scalar("SELECT current_setting('application_name')")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(name.ends_with("/full-test"), "{name}");
    }

    #[test]
    fn create_connection_names_the_pool_after_its_database() {
        assert_eq!(
            database_name("postgres://user@host:5432/talky"),
            Some("talky")
        );
        assert_eq!(
            database_name("postgres://user@host/earworm_prod?sslmode=disable"),
            Some("earworm_prod")
        );
        assert_eq!(database_name("postgres://user@host"), None);
    }
}
