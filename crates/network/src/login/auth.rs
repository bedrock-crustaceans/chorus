use crate::http::HttpsClient;
use bedrock::auth::{AuthError, AuthOIDC};
use bedrock::network::error::LoginError;
use bevy_app::{App, Plugin, PreUpdate, Startup};
use bevy_ecs::prelude::{In, Res, ResMut, Resource};
use bevy_platform::cell::SyncCell;
use chorus_core::config::ServerConfig;
use chorus_core::schedule::{Budget, Priority, Scheduler, Wake};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};
use tracing::{debug, warn};

const REFRESH_INTERVAL: Duration = Duration::from_secs(60 * 60);
const UNKNOWN_KEY_REFRESH_INTERVAL: Duration = Duration::from_secs(60);
const POLL_INTERVAL: Duration = Duration::from_millis(5);
const FIRST_RETRY_DELAY: Duration = Duration::from_secs(5);
const MAX_RETRY_DELAY: Duration = Duration::from_secs(5 * 60);

type Fetch = Pin<Box<dyn Future<Output = Result<AuthOIDC, AuthError>> + Send>>;

struct AuthKeyTask;

pub struct LoginAuthOIDC;

impl Plugin for LoginAuthOIDC {
    fn build(&self, app: &mut App) {
        Scheduler::register::<AuthKeyTask, _>(app.world_mut(), Priority::Io, update_keys);
        app.init_resource::<AuthKeys>().add_systems(Startup, enable_keys).add_systems(PreUpdate, wake_due_refresh);
    }
}

#[derive(Resource)]
pub struct AuthKeys {
    enabled: bool,
    client: HttpsClient,
    oidc: Option<Arc<AuthOIDC>>,
    fetch: Option<SyncCell<Fetch>>,
    failures: u32,
    next_refresh: Instant,
}

impl Default for AuthKeys {
    fn default() -> Self {
        Self {
            enabled: false,
            client: HttpsClient::default(),
            oidc: None,
            fetch: None,
            failures: 0,
            next_refresh: Instant::now(),
        }
    }
}

impl AuthKeys {
    pub fn oidc(&self) -> Option<Arc<AuthOIDC>> {
        self.oidc.clone()
    }

    pub fn is_refreshing(&self) -> bool {
        self.enabled && (self.fetch.is_some() || self.failures > 0 || self.is_due(Instant::now()))
    }

    pub fn request_refresh(&mut self, error: &LoginError, now: Instant) -> bool {
        let Some(oidc) = &self.oidc else {
            return self.is_refreshing();
        };
        let LoginError::Auth(AuthError::UnknownKeyId(kid)) = error else {
            return false;
        };
        if self.enabled && !self.is_refreshing() && oidc.claim_refresh(kid, now) {
            debug!("refreshing the auth keys, a login is signed with the unknown key {kid}");
            self.next_refresh = now;
        }
        self.is_refreshing()
    }

    fn is_due(&self, now: Instant) -> bool {
        self.enabled && self.fetch.is_none() && now >= self.next_refresh
    }

    fn start(&self) -> Fetch {
        let client = self.client.clone();
        match self.oidc.as_deref().cloned() {
            Some(oidc) => Box::pin(async move {
                oidc.refresh_async(&client).await?;
                Ok(oidc)
            }),
            None => Box::pin(async move {
                let mut oidc = AuthOIDC::fetch_async(&client).await?;
                oidc.refresh_interval = UNKNOWN_KEY_REFRESH_INTERVAL;
                Ok(oidc)
            }),
        }
    }

    fn update(&mut self, now: Instant) -> Wake {
        if !self.enabled {
            return Wake::Done;
        }
        if self.is_due(now) {
            self.fetch = Some(SyncCell::new(self.start()));
        }
        let Some(fetch) = &mut self.fetch else {
            return Wake::At(self.next_refresh);
        };
        match fetch.get().as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Pending => Wake::At(now + POLL_INTERVAL),
            Poll::Ready(result) => {
                self.fetch = None;
                self.finish(result, now);
                Wake::At(self.next_refresh)
            }
        }
    }

    fn finish(&mut self, result: Result<AuthOIDC, AuthError>, now: Instant) {
        let delay = match result {
            Ok(oidc) => {
                debug!("refreshed the auth keys");
                self.oidc = Some(Arc::new(oidc));
                self.failures = 0;
                REFRESH_INTERVAL
            }
            Err(error) => {
                let delay = retry_delay(self.failures);
                self.failures = self.failures.saturating_add(1);
                warn!("could not refresh the auth keys, retrying in {} s: {error}", delay.as_secs());
                delay
            }
        };
        self.next_refresh = now + delay;
    }
}

fn retry_delay(failures: u32) -> Duration {
    FIRST_RETRY_DELAY.saturating_mul(2u32.saturating_pow(failures)).min(MAX_RETRY_DELAY)
}

fn enable_keys(server: Res<ServerConfig>, mut keys: ResMut<AuthKeys>, mut scheduler: ResMut<Scheduler>) {
    if !server.authentication {
        debug!("authentication is disabled, not fetching the auth keys");
        return;
    }
    keys.enabled = true;
    let _ = keys.update(Instant::now());
    scheduler.wake::<AuthKeyTask>();
}

fn wake_due_refresh(keys: Res<AuthKeys>, mut scheduler: ResMut<Scheduler>) {
    if keys.is_due(Instant::now()) {
        scheduler.wake::<AuthKeyTask>();
    }
}

fn update_keys(_budget: In<Budget>, mut keys: ResMut<AuthKeys>) -> Wake {
    keys.update(Instant::now())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use bedrock::auth::JwkSet;

    fn oidc(refresh_interval: Duration) -> AuthOIDC {
        let jwks: JwkSet = serde_json::from_str(r#"{"keys":[]}"#).unwrap();
        let mut oidc = AuthOIDC::new("issuer", AuthOIDC::AUDIENCE, "https://jwks.invalid", jwks);
        oidc.refresh_interval = refresh_interval;
        oidc
    }

    fn unknown_key() -> LoginError {
        AuthError::UnknownKeyId("rotated".to_owned()).into()
    }

    pub(crate) fn enabled_keys() -> AuthKeys {
        AuthKeys { enabled: true, ..AuthKeys::default() }
    }

    pub(crate) fn finish_refresh(keys: &mut AuthKeys, refresh_interval: Duration) {
        keys.finish(Ok(oidc(refresh_interval)), Instant::now());
    }

    #[test]
    fn an_unknown_key_requests_a_refresh() {
        let mut keys = enabled_keys();
        finish_refresh(&mut keys, Duration::ZERO);
        assert!(!keys.is_refreshing());
        assert!(keys.request_refresh(&unknown_key(), Instant::now()));
        assert!(keys.is_due(Instant::now()));
    }

    #[test]
    fn an_unknown_key_right_after_a_refresh_is_final() {
        let mut keys = enabled_keys();
        finish_refresh(&mut keys, UNKNOWN_KEY_REFRESH_INTERVAL);
        assert!(!keys.request_refresh(&unknown_key(), Instant::now()));
    }

    #[test]
    fn any_login_waits_for_the_first_keys() {
        let mut keys = enabled_keys();
        assert!(keys.request_refresh(&LoginError::NotAuthenticated, Instant::now()));
        finish_refresh(&mut keys, Duration::ZERO);
        assert!(!keys.request_refresh(&LoginError::NotAuthenticated, Instant::now()));
    }

    #[test]
    fn a_failed_refresh_is_retried_with_growing_delays() {
        let mut keys = enabled_keys();
        let now = Instant::now();
        keys.finish(Err(AuthError::Unsupported), now);
        assert_eq!(keys.next_refresh, now + FIRST_RETRY_DELAY);
        keys.finish(Err(AuthError::Unsupported), now);
        assert_eq!(keys.next_refresh, now + FIRST_RETRY_DELAY * 2);
        assert!(keys.is_refreshing());
        assert_eq!(retry_delay(u32::MAX), MAX_RETRY_DELAY);
        finish_refresh(&mut keys, Duration::ZERO);
        assert!(!keys.is_refreshing());
    }

    #[test]
    fn a_failed_refresh_keeps_the_known_keys() {
        let mut keys = enabled_keys();
        finish_refresh(&mut keys, Duration::ZERO);
        keys.finish(Err(AuthError::Unsupported), Instant::now());
        assert!(keys.oidc().is_some());
    }

    #[test]
    fn disabled_keys_are_never_fetched() {
        let mut keys = AuthKeys::default();
        assert_eq!(keys.update(Instant::now()), Wake::Done);
        assert!(keys.fetch.is_none());
        assert!(!keys.request_refresh(&LoginError::NotAuthenticated, Instant::now()));
    }

    #[test]
    #[ignore = "needs the network"]
    fn the_published_keys_are_fetched_and_refreshed() {
        let mut keys = enabled_keys();
        for _ in 0..2 {
            keys.next_refresh = Instant::now();
            let start = Instant::now();
            let mut longest = Duration::ZERO;
            loop {
                let poll = Instant::now();
                keys.update(poll);
                longest = longest.max(poll.elapsed());
                if keys.fetch.is_none() {
                    break;
                }
                std::thread::sleep(POLL_INTERVAL);
            }
            println!("took {:?}, longest poll {longest:?}", start.elapsed());
            assert_eq!(keys.failures, 0);
        }
        assert!(keys.oidc().is_some());
    }
}
