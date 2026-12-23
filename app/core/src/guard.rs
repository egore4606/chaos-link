use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use url::Url;

const MAX_FAILURES: u32 = 10;
const MAX_TRACKED_ADDRESSES: usize = 5000;
const LOCKOUT_WINDOW: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy)]
struct FailureEntry {
    count: u32,
    until: Instant,
}

/// Decides who may open a room WebSocket and rate-limits password guessing.
#[derive(Debug)]
pub struct ConnectionGuard {
    allowed_directory_origin: Option<String>,
    allow_loopback_origins: bool,
    failures: Mutex<HashMap<String, FailureEntry>>,
}

impl ConnectionGuard {
    pub fn new(directory_url: Option<&str>, allow_loopback_origins: bool) -> Self {
        let allowed_directory_origin = directory_url.and_then(parse_origin);
        Self {
            allowed_directory_origin,
            allow_loopback_origins,
            failures: Mutex::new(HashMap::new()),
        }
    }

    /// Extracts the real client address.
    /// Cloudflare Tunnel connects from loopback and forwards the real visitor IP in
    /// `CF-Connecting-IP`; that header is ignored on non-loopback connections so it
    /// cannot be forged directly. IPv6 clients are grouped by `/64` prefix.
    pub fn client_address(remote: IpAddr, cf_connecting_ip: Option<&str>) -> Option<String> {
        let ip = if remote.is_loopback() {
            let header = cf_connecting_ip?.trim();
            if header.is_empty() {
                return None;
            }
            header.parse::<IpAddr>().ok()?
        } else {
            remote
        };

        let normalized = match ip {
            IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
                Some(v4) => IpAddr::V4(v4),
                None => IpAddr::V6(v6),
            },
            IpAddr::V4(v4) => IpAddr::V4(v4),
        };

        match normalized {
            IpAddr::V4(v4) => Some(v4.to_string()),
            IpAddr::V6(v6) => {
                let mut segs = v6.segments();
                segs[4] = 0;
                segs[5] = 0;
                segs[6] = 0;
                segs[7] = 0;
                Some(format!("{}/64", Ipv6Addr::from(segs)))
            }
        }
    }

    /// Browsers may connect only from the room's own host or from the configured
    /// shared website. Non-browser clients without an `Origin` header are allowed.
    pub fn is_allowed_origin(&self, origin: Option<&str>, host_header: Option<&str>) -> bool {
        let Some(origin_raw) = origin.map(str::trim).filter(|s| !s.is_empty()) else {
            return true;
        };

        let Ok(uri) = Url::parse(origin_raw) else {
            return false;
        };
        if !matches!(uri.scheme(), "http" | "https") {
            return false;
        }

        if let Some(host) = host_header.map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(origin_authority) = url_authority(&uri) {
                if origin_authority.eq_ignore_ascii_case(host) {
                    return true;
                }
            }
        }

        if self.allow_loopback_origins && is_loopback_url(&uri) {
            return true;
        }

        if let Some(allowed) = &self.allowed_directory_origin {
            if let Some(origin_str) = parse_origin(origin_raw) {
                if origin_str.eq_ignore_ascii_case(allowed) {
                    return true;
                }
            }
        }

        false
    }

    pub fn is_locked_out(&self, address: Option<&str>) -> bool {
        self.is_locked_out_at(address, Instant::now())
    }

    pub fn is_locked_out_at(&self, address: Option<&str>, now: Instant) -> bool {
        let Some(addr) = address else {
            return false;
        };
        let guard = match self.failures.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard
            .get(addr)
            .is_some_and(|entry| entry.until > now && entry.count >= MAX_FAILURES)
    }

    pub fn record_failure(&self, address: Option<&str>) {
        self.record_failure_at(address, Instant::now());
    }

    pub fn record_failure_at(&self, address: Option<&str>, now: Instant) {
        let Some(addr) = address else {
            return;
        };
        let mut guard = match self.failures.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if guard.len() >= MAX_TRACKED_ADDRESSES {
            guard.retain(|_, entry| entry.until > now);
        }
        if guard.len() >= MAX_TRACKED_ADDRESSES {
            guard.clear();
        }
        let next = match guard.get(addr) {
            Some(entry) if entry.until > now => FailureEntry {
                count: entry.count.saturating_add(1),
                until: entry.until,
            },
            _ => FailureEntry {
                count: 1,
                until: now + LOCKOUT_WINDOW,
            },
        };
        guard.insert(addr.to_string(), next);
    }

    /// Constant-time comparison of two secrets via SHA-256 digest comparison.
    pub fn secret_equals(left: &str, right: &str) -> bool {
        let left_hash = Sha256::digest(left.as_bytes());
        let right_hash = Sha256::digest(right.as_bytes());
        let mut diff = 0u8;
        for (a, b) in left_hash.iter().zip(right_hash.iter()) {
            diff |= std::hint::black_box(a ^ b);
        }
        std::hint::black_box(diff) == 0
    }
}

/// Token bucket allowing short click bursts while rejecting floods.
#[derive(Debug)]
pub struct MessageBudget {
    capacity: f64,
    per_second: f64,
    tokens: f64,
    last: Instant,
}

impl Default for MessageBudget {
    fn default() -> Self {
        Self::new()
    }
}

impl MessageBudget {
    pub fn new() -> Self {
        Self::new_at(Instant::now())
    }

    pub fn new_at(now: Instant) -> Self {
        Self {
            capacity: 30.0,
            per_second: 5.0,
            tokens: 30.0,
            last: now,
        }
    }

    pub fn try_take(&mut self) -> bool {
        self.try_take_at(Instant::now())
    }

    pub fn try_take_at(&mut self, now: Instant) -> bool {
        let elapsed = now.saturating_duration_since(self.last).as_secs_f64();
        self.tokens = (self.tokens + elapsed * self.per_second).min(self.capacity);
        self.last = now;
        if self.tokens < 1.0 {
            return false;
        }
        self.tokens -= 1.0;
        true
    }
}

pub fn parse_origin(raw: &str) -> Option<String> {
    let url = Url::parse(raw.trim()).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let origin = url.origin();
    if !origin.is_tuple() {
        return None;
    }
    Some(origin.ascii_serialization())
}

fn url_authority(url: &Url) -> Option<String> {
    let host = url.host_str()?;
    Some(match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_string(),
    })
}

pub fn is_loopback_url(url: &Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(domain)) => domain.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(v4)) => v4.is_loopback(),
        Some(url::Host::Ipv6(v6)) => v6.is_loopback(),
        None => false,
    }
}
